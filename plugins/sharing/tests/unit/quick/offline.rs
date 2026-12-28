use super::*;
use crate::test_place::noise;

#[test]
fn what_we_write_is_what_we_read() {
    assert_eq!(Offline::read(&request("ABCD", "PC", b"me", 5)), Some(Offline::Request(b"me".into())));
    assert_eq!(Offline::read(&response(true)), Some(Offline::Response(true)));
    assert_eq!(Offline::read(&response(false)), Some(Offline::Response(false)));
    assert_eq!(Offline::read(&keep_alive(true, 9)), Some(Offline::KeepAlive { answer: true, number: 9 }));
    assert_eq!(Offline::read(&disconnection(false)), Some(Offline::Disconnection { wants_answer: false }));
    assert_eq!(Offline::read(&disconnection(true)), Some(Offline::Disconnection { wants_answer: false }));
    for (last, body) in [(false, vec![1, 2, 3]), (true, vec![])] {
        let part = || Chunk { payload: 1 << 62, is_file: true, total: 3, offset: 3, last, body: body.clone() };
        assert_eq!(Offline::read(&chunk(&part())), Some(Offline::Chunk(part())));
    }
}

#[test]
fn an_older_answer_has_only_a_status() {
    let answer = |status| frame(RESPONSE, 3, Out::new().number(1, status));
    assert_eq!(Offline::read(&answer(0)), Some(Offline::Response(true)));
    assert_eq!(Offline::read(&answer(8)), Some(Offline::Response(false)));
}

#[test]
fn unknown_is_skipped_and_broken_is_refused() {
    assert_eq!(Offline::read(&frame(4, 5, Out::new())), Some(Offline::Other));
    let stream = Out::new().number(1, 1).bytes(2, Out::new().number(1, 1).number(2, 3)).bytes(3, "");
    assert_eq!(Offline::read(&frame(PAYLOAD, 4, stream)), Some(Offline::Other));
    let negative = Out::new().number(1, 1).number(2, 2).number(3, u64::MAX);
    assert_eq!(Offline::read(&frame(PAYLOAD, 4, Out::new().number(1, 1).bytes(2, negative).bytes(3, ""))), None);
    assert_eq!(Offline::read(b""), None);
    let good = chunk(&Chunk { payload: 1, is_file: true, total: 3, offset: 0, last: false, body: vec![1; 30] });
    for seed in 0..3000 {
        let (mut bytes, noise) = (good.clone(), noise(seed, 4));
        bytes[usize::from(noise[0]) % good.len()] = noise[1];
        bytes.truncate(usize::from(noise[2]));
        let _ = Offline::read(&bytes);
    }
}
