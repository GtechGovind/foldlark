use super::*;

fn item(name: &str, payload: u64, size: u64, is_file: bool) -> Item {
    Item { payload, name: name.into(), size, is_file, token: None }
}

#[test]
fn what_we_write_is_what_we_read() {
    let items = vec![item("a.jpg", 7, 100, true), item("", 1 << 61, 0, true)];
    let ours = vec![Item { token: Some([5; 16]), ..items[0].clone() }, items[1].clone()];
    assert_eq!(Sharing::read(&introduction(&ours)), Some(Sharing::Introduction(ours)));
    assert_eq!(Sharing::read(&introduction(&items)), Some(Sharing::Introduction(items)));
    for answer in [Answer::Accept, Answer::Reject, Answer::NoRoom, Answer::Unsupported, Answer::TooLate] {
        assert_eq!(Sharing::read(&response(answer, &[])), Some(Sharing::Response(answer, vec![])));
        assert_eq!(answer.code().is_none(), answer == Answer::Accept);
    }
    let have = vec![0, 7, 1 << 40];
    assert_eq!(Sharing::read(&response(Answer::Accept, &have)), Some(Sharing::Response(Answer::Accept, have)));
    for proofs in [None, Some(vec![3; 40])] {
        let said = Sharing::read(&key_encryption(&[1; 78], proofs.as_deref()));
        assert_eq!(said, Some(Sharing::KeyEncryption(proofs.clone())));
        assert_eq!(Sharing::read(&key_result(proofs.as_deref())), Some(Sharing::KeyResult(proofs)));
    }
    assert_eq!(Sharing::read(&cancel()), Some(Sharing::Cancel));
}

#[test]
fn a_text_becomes_a_file_and_bad_sizes_are_refused() {
    let text = Out::new().bytes(2, "example.org").number(3, 2).number(4, 5).number(5, 19);
    let read = Sharing::read(&frame(INTRODUCTION, 2, Out::new().bytes(2, text)));
    assert_eq!(read, Some(Sharing::Introduction(vec![item("example.org.txt", 5, 19, false)])));
    let negative = Out::new().bytes(1, "a").number(3, 1).number(4, -5_i64 as u64);
    assert_eq!(Sharing::read(&frame(INTRODUCTION, 2, Out::new().bytes(1, negative))), None);
}

#[test]
fn phones_learn_what_kind_a_file_is() {
    assert_eq!(kind("A.JPG"), (1, "image/jpeg"));
    assert_eq!(kind("clip.mp4").0, 2);
    assert_eq!(kind("folder.zip"), (0, "application/zip"));
    assert_eq!(kind("none"), (0, "application/octet-stream"));
}
