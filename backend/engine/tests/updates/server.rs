//! Plays GitHub on this PC, for one test.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

/// What comes for one address.
#[derive(Clone)]
pub enum Page {
    Whole(Vec<u8>),
    /// Only so many bytes, and then the line is cut.
    Half(Vec<u8>, usize),
    /// The first bytes, and then nothing for a long time.
    Hangs(Vec<u8>),
    Status(u16),
    /// Another address of the same server, as GitHub does it.
    Moved(String),
}

#[derive(Clone)]
pub struct Server {
    pub port: u16,
    pages: Arc<Mutex<HashMap<String, Page>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Server {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = Self { port, pages: Arc::default(), asked: Arc::default() };
        let this = server.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let this = this.clone();
                thread::spawn(move || this.answer(stream));
            }
        });
        server
    }

    pub fn put(&self, path: &str, page: Page) {
        self.pages.lock().unwrap().insert(path.into(), page);
    }

    /// Everything that was asked, as it arrived.
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    fn answer(&self, mut stream: TcpStream) {
        let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
        let asked: Vec<_> = lines.by_ref().map_while(Result::ok).take_while(|line| !line.is_empty()).collect();
        let Some(path) = asked.first().and_then(|line| line.split(' ').nth(1)).map(str::to_owned) else { return };
        self.asked.lock().unwrap().push(asked.join("\n"));
        let page = self.pages.lock().unwrap().get(&path).cloned().unwrap_or(Page::Status(404));
        let head = |status: u16, more: &str| format!("HTTP/1.1 {status} X\r\nConnection: close\r\n{more}\r\n");
        let length = |bytes: &[u8]| head(200, &format!("Content-Length: {}\r\n", bytes.len()));
        // The other side may stop listening in any of these.
        let _ = match page {
            Page::Whole(bytes) => stream.write_all(&[length(&bytes).as_bytes(), &bytes].concat()),
            Page::Half(bytes, end) => stream.write_all(&[length(&bytes).as_bytes(), &bytes[..end]].concat()),
            Page::Hangs(bytes) => {
                let _ = stream.write_all(&[length(&bytes).as_bytes(), &bytes[..1]].concat());
                thread::sleep(Duration::from_secs(60));
                Ok(())
            }
            Page::Status(status) => stream.write_all(head(status, "Content-Length: 0\r\n").as_bytes()),
            Page::Moved(to) => {
                let to = format!("Location: http://127.0.0.1:{}{to}\r\nContent-Length: 0\r\n", self.port);
                stream.write_all(head(302, &to).as_bytes())
            }
        };
    }
}
