use std::thread;

use super::*;
use crate::test_place::noise;

fn answer(name: &str, kind: u16) -> Vec<u8> {
    let mut message = question().to_vec();
    message[HEAD] = 1;
    message.extend([0, 1]);
    message.extend(kind.to_be_bytes());
    message.extend((name.len() as u16).to_be_bytes());
    message.extend(name.as_bytes());
    message.extend([0; 5]);
    message.extend([0xAB; 32]);
    let size = message.len() as u16;
    message[2..4].copy_from_slice(&size.to_be_bytes());
    message
}

#[test]
fn an_answer_has_the_length_of_the_published_example() {
    // The example in the specification has a name of 11 letters and 97 bytes.
    assert_eq!(answer("ANMI-DESKTO", 9).len(), 97);
    let pc = Pc { id: "abababababababab".into(), name: "Kitchen".into() };
    assert_eq!(read(&answer("Kitchen", 9)), Some(pc));
    assert_eq!(read(&answer("Xbox", 1)), None);
    assert_eq!(read(&answer("", 9)), None);
    assert_eq!(read(&question()), None);
    let whole = answer("Kitchen", 9);
    for size in 0..whole.len() {
        assert_eq!(read(&whole[..size]), None, "{size}");
    }
    for seed in 0..3000 {
        let mut bytes = whole.clone();
        let noise = noise(seed, 8);
        noise.chunks(2).for_each(|two| bytes[usize::from(two[0]) % whole.len()] = two[1]);
        let _ = read(&bytes);
    }
}

#[test]
fn everybody_who_answers_is_found_once() {
    let (pc, asker) = (UdpSocket::bind("127.0.0.1:0").unwrap(), UdpSocket::bind("127.0.0.1:0").unwrap());
    let to = pc.local_addr().unwrap();
    let other = thread::spawn(move || {
        let mut bytes = [0; 100];
        let (size, from) = pc.recv_from(&mut bytes).unwrap();
        assert_eq!(bytes[..size], question());
        for message in [b"x".to_vec(), answer("One", 9), answer("One", 9), answer("Two", 11)] {
            pc.send_to(&message, from).unwrap();
        }
    });
    let found = ask(&asker, to, Duration::from_millis(500)).unwrap();
    other.join().unwrap();
    assert_eq!(found.iter().map(|pc| pc.name.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
}

/// Asks the Windows of this PC, and nobody else. It answers only when "Nearby sharing" is on.
#[test]
#[ignore = "depends on a setting of Windows"]
fn windows_itself_understands_the_question() {
    let asker = UdpSocket::bind("127.0.0.1:0").unwrap();
    let to = (std::net::Ipv4Addr::LOCALHOST, PORT).into();
    println!("answers: {}", ask(&asker, to, Duration::from_secs(2)).unwrap().len());
}
