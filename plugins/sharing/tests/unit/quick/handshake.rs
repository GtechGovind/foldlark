use std::{
    net::{Shutdown, TcpListener, TcpStream},
    thread,
};

use super::*;
use crate::test_place::noise;

fn pair() -> (Wire, Wire) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let one = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    (Wire(one), Wire(listener.accept().unwrap().0))
}

#[test]
fn both_sides_know_the_same() {
    let (mut one, mut other) = pair();
    let client = thread::spawn(move || client(&mut one).unwrap());
    let server = server(&mut other).unwrap();
    assert_eq!(client.join().unwrap(), server);
    assert!(server.code.len() == 4 && server.code.bytes().all(|digit| digit.is_ascii_digit()));
}

#[test]
fn the_code_is_made_as_the_phone_does_it() {
    // Worked out by hand: 1*1, 2*31, -1*961 and so on.
    let mut secret = [0; 32];
    assert_eq!(code(&secret), "0000");
    secret[..3].copy_from_slice(&[1, 2, 255]);
    assert_eq!(code(&secret), format!("{:04}", 961 - 1 - 62));
}

#[test]
fn keys_keep_their_sign() {
    let mut point = [1; 64];
    (point[0], point[1], point[32]) = (0, 0, 200);
    let key = public_key(&point).done();
    let read = Message::read(&key).unwrap().message(2).unwrap();
    assert_eq!((read.bytes(1).unwrap().len(), read.bytes(2).unwrap().len()), (30, 33));
    assert_eq!(super::point(&key).unwrap(), point);
    let wrong = Out::new().number(1, 1).bytes(2, Out::new().bytes(1, [1; 33]).bytes(2, [1; 32]));
    assert_eq!(super::point(wrong.as_ref()), None);
}

#[test]
fn a_key_that_was_not_promised_ends_it() {
    let (mut one, mut other) = pair();
    let server = thread::spawn(move || server(&mut other));
    let promise = Out::new().number(1, CIPHER).bytes(2, [0; 64]);
    let init = Out::new().number(1, 1).bytes(2, [0; 32]).bytes(3, promise).bytes(4, NEXT);
    one.write(&message(CLIENT_INIT, init)).unwrap();
    one.read(LARGEST).unwrap();
    one.write(&message(CLIENT_FINISH, Out::new().bytes(1, public_key(&KeyPair::new().unwrap().public)))).unwrap();
    assert_eq!(server.join().unwrap(), Err(BAD));
    assert_eq!(Message::read(&one.read(LARGEST).unwrap()).unwrap().number(1), Some(ALERT));
}

#[test]
fn random_answers_end_it() {
    for seed in 0..60 {
        for is_client in [false, true] {
            let (mut one, mut other) = pair();
            one.write(&noise(seed, seed as usize * 3)).unwrap();
            let kind = if is_client { SERVER_INIT } else { CLIENT_INIT };
            one.write(&message(kind, Out::new().number(1, 1).bytes(2, noise(seed, 32)).number(3, CIPHER))).unwrap();
            one.0.shutdown(Shutdown::Write).unwrap();
            let result = if is_client { client(&mut other) } else { server(&mut other) };
            assert!(result.is_err());
        }
    }
    let (mut one, mut other) = pair();
    one.write(&vec![0; LARGEST + 1]).unwrap();
    assert_eq!(server(&mut other), Err("damaged"));
}
