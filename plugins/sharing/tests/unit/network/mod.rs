use std::{
    io::Read,
    net::TcpListener,
    thread,
    time::{Duration, Instant},
};

use super::*;

#[test]
fn hanging_up_wakes_who_waits() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    for wait in [0, 100] {
        let _other = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let mut stream = listener.accept().unwrap().0;
        stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let copy = stream.try_clone().unwrap();
        let reading = thread::spawn(move || stream.read(&mut [0; 10]).unwrap_or(0));
        thread::sleep(Duration::from_millis(wait));
        let start = Instant::now();
        while !reading.is_finished() {
            hang_up(&copy);
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(reading.join().unwrap(), 0);
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}

#[test]
fn the_address_is_one_of_a_home_or_missing() {
    match address() {
        Ok(address) => assert!(!address.is_loopback() && !address.is_unspecified()),
        Err(code) => assert_eq!(code, "no_network"),
    }
}
