//! A small web server that asks a function for every answer.

use crate::support::slow_down;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::Arc,
    thread,
};

pub struct Request {
    pub verb: String,
    /// As it was sent, with what comes after a question mark.
    pub address: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(own, _)| own == name).map(|(_, value)| &**value)
    }
}

#[derive(Default)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
    /// Says that all of the body comes, but ends after so many bytes.
    pub cut_after: Option<usize>,
    pub is_slow: bool,
}

pub fn status(status: u16) -> Response {
    Response { status, ..Response::default() }
}

/// `answer` gets every request. `takes` may end a connection while a body arrives, by its size so far.
pub fn serve(
    answer: impl Fn(&Request) -> Response + Send + Sync + 'static,
    takes: impl Fn(&Request, usize) -> bool + Send + Sync + 'static,
) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let both = Arc::new((answer, takes));
    thread::spawn(move || {
        for stream in listener.incoming() {
            let both = both.clone();
            // A client that goes away is no problem.
            thread::spawn(move || drop(talk(stream.unwrap(), &both.0, &both.1)));
        }
    });
    port
}

fn talk(
    stream: TcpStream,
    answer: &impl Fn(&Request) -> Response,
    takes: &impl Fn(&Request, usize) -> bool,
) -> std::io::Result<()> {
    let mut output = stream.try_clone()?;
    let mut input = BufReader::new(stream);
    loop {
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let mut words = line.split(' ').map(str::to_owned);
        let (verb, address) = (words.next().unwrap(), words.next().unwrap());
        let mut request = Request { verb, address, headers: Vec::new(), body: Vec::new() };
        loop {
            let mut line = String::new();
            input.read_line(&mut line)?;
            let Some((name, value)) = line.trim_end().split_once(": ") else { break };
            request.headers.push((name.to_lowercase(), value.to_owned()));
        }
        let lengths = request.headers.iter().filter(|(name, _)| name == "content-length");
        assert!(lengths.count() <= 1, "two lengths");
        let size: usize = request.header("content-length").map_or(0, |size| size.parse().unwrap());
        let mut piece = vec![0; 64 * 1024];
        while request.body.len() < size {
            let most = piece.len().min(size - request.body.len());
            let read = input.read(&mut piece[..most])?;
            request.body.extend(&piece[..read]);
            if read == 0 || !takes(&request, request.body.len()) {
                return Ok(());
            }
        }
        let response = answer(&request);
        let mut head = format!("HTTP/1.1 {} X\r\n", response.status);
        if response.headers.iter().all(|(name, _)| *name != "Content-Length") {
            head += &format!("Content-Length: {}\r\n", response.body.len());
        }
        for (name, value) in &response.headers {
            head += &format!("{name}: {value}\r\n");
        }
        output.write_all(format!("{head}\r\n").as_bytes())?;
        if request.verb != "HEAD" {
            match response.cut_after {
                Some(cut) => return output.write_all(&response.body[..cut]),
                None => {
                    for piece in response.body.chunks(64 * 1024) {
                        slow_down(response.is_slow);
                        output.write_all(piece)?;
                    }
                }
            }
        }
    }
}

/// The part of `body` that was asked for, with the right status.
pub fn ranged(request: &Request, body: &[u8]) -> Response {
    let start = request.header("range").map(|range| range[6..range.len() - 1].parse::<usize>().unwrap());
    match start {
        None => Response { body: body.to_vec(), ..status(200) },
        Some(start) if start >= body.len() => status(416),
        Some(start) => Response {
            headers: vec![("Content-Range", format!("bytes {start}-{}/{}", body.len() - 1, body.len()))],
            body: body[start..].to_vec(),
            ..status(206)
        },
    }
}

pub fn decode(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let digits = [rest.next().unwrap(), rest.next().unwrap()];
            bytes.push(u8::from_str_radix(std::str::from_utf8(&digits).unwrap(), 16).unwrap());
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8(bytes).unwrap()
}
