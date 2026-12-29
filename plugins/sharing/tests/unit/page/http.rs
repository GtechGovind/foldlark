use std::{net::TcpListener, thread};

use super::*;

/// What the server makes of these bytes.
fn read(bytes: &[u8]) -> Option<Talk> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut guest = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    guest.write_all(bytes).unwrap();
    guest.shutdown(Shutdown::Write).unwrap();
    Talk::read(listener.accept().unwrap().0)
}

#[test]
fn a_request_is_read_with_its_body() {
    let mut talk =
        read(b"PUT /key/file/3 HTTP/1.1\r\nHost: 1.2.3.4:5\r\nUSER-agent: x\r\ncontent-length: 5\r\n\r\nhello more")
            .unwrap();
    assert_eq!((talk.head.method.as_str(), talk.head.path.as_str()), ("PUT", "/key/file/3"));
    assert_eq!((talk.head.host.as_str(), talk.head.agent.as_str(), talk.head.length), ("1.2.3.4:5", "x", Some(5)));
    assert_eq!(talk.body(5).unwrap(), b"hello");
    // Shorter than it said, and longer than we take.
    assert!(read(b"POST / HTTP/1.1\r\ncontent-length: 5\r\n\r\nhi").unwrap().body(9).is_none());
    assert!(read(b"POST / HTTP/1.1\r\ncontent-length: 5\r\n\r\nhello").unwrap().body(4).is_none());
}

#[test]
fn what_is_no_request_gets_no_answer() {
    for bytes in [
        &b""[..],
        b"\r\n\r\n",
        b"GET / HTTP/1.1\r\n",
        b"GET /\r\n\r\n",
        b"GET / HTTP/2\r\n\r\n",
        b"GET http://other/ HTTP/1.1\r\n\r\n",
        b"GET / HTTP/1.1 x\r\n\r\n",
        b"GET / HTTP/1.1\r\nno colon\r\n\r\n",
        b"GET / HTTP/1.1\r\nHost: \xFF\r\n\r\n",
        b"PUT / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n",
        b"PUT / HTTP/1.1\r\nUpload-Offset: -1\r\n\r\n",
        b"PUT / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n",
        b"PUT / HTTP/1.1\r\nContent-Length: -1\r\n\r\n",
        b"PUT / HTTP/1.1\r\nContent-Length: 99999999999999999999\r\n\r\n",
        &[b'a'; 20_000],
    ] {
        assert!(read(bytes).is_none(), "{:?}", String::from_utf8_lossy(&bytes[..bytes.len().min(80)]));
    }
}

#[test]
fn random_bytes_do_no_harm() {
    for seed in 0..200 {
        let mut bytes = crate::test_place::noise(seed, 600);
        if seed % 2 == 0 {
            bytes.splice(0..0, *b"GET / HTTP/1.1\r\nHost: ");
            bytes.iter_mut().for_each(|byte| *byte &= 127);
            bytes.extend(b"\r\n\r\n");
        }
        if let Some(mut talk) = read(&bytes) {
            let _ = talk.body(1000);
        }
    }
}

#[test]
fn a_guest_who_says_nothing_is_dropped_when_we_close() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let _guest = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let stream = listener.accept().unwrap().0;
    let copy = stream.try_clone().unwrap();
    let reading = thread::spawn(move || Talk::read(stream).is_none());
    copy.shutdown(Shutdown::Both).unwrap();
    assert!(reading.join().unwrap());
}

#[test]
fn parts_of_a_file_are_counted_right() {
    for (range, expected) in [
        (None, Ok(None)),
        (Some("bytes=0-"), Ok(Some((0, 100)))),
        (Some("bytes=10-19"), Ok(Some((10, 10)))),
        (Some("bytes=90-500"), Ok(Some((90, 10)))),
        (Some("bytes=-5"), Ok(Some((95, 5)))),
        (Some("bytes=-500"), Ok(Some((0, 100)))),
        (Some("bytes=0-18446744073709551615"), Ok(Some((0, 100)))),
        (Some("bytes=100-"), Err(())),
        (Some("bytes=-0"), Err(())),
        (Some("bytes=5-4"), Ok(None)),
        (Some("bytes=0-1,5-6"), Ok(None)),
        (Some("lines=1-2"), Ok(None)),
        (Some("bytes=x-y"), Ok(None)),
    ] {
        assert_eq!(part(range, 100), expected, "{range:?}");
    }
}

#[test]
fn a_name_cannot_add_lines_to_the_answer() {
    assert_eq!(
        save_as("a \"b\"\r\nX: é.txt"),
        "Content-Disposition: attachment; filename=\"a _b___X: _.txt\"; filename*=UTF-8''a%20%22b%22%0D%0AX%3A%20%C3%A9.txt\r\n"
    );
}
