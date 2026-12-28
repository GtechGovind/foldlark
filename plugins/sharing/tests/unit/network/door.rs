use std::io::{Read, Write};

use super::*;

#[test]
fn windows_counts_what_went_each_way() {
    let listener = open(Ipv4Addr::LOCALHOST).unwrap();
    let mut one = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let mut other = listener.accept().unwrap().0;
    one.write_all(b"hello").unwrap();
    other.read_exact(&mut [0; 5]).unwrap();
    other.write_all(b"yes").unwrap();
    one.read_exact(&mut [0; 3]).unwrap();
    assert_eq!(traffic(&other), Some((3, 5)));
}
