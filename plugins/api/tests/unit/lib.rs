use super::*;

#[test]
fn messages_arrive_as_they_were_sent() {
    let mut pipe = Vec::new();
    write_message(&mut pipe, &ToPlugin::Ask { id: 7, body: "ä\n".into() }).unwrap();
    write_message(&mut pipe, &ToPlugin::Cancel { id: 7 }).unwrap();
    let mut pipe = pipe.as_slice();
    assert!(matches!(read_message(&mut pipe), Ok(ToPlugin::Ask { id: 7, body }) if body == "ä\n"));
    assert!(matches!(read_message(&mut pipe), Ok(ToPlugin::Cancel { id: 7 })));
    assert!(read_message::<ToPlugin>(&mut pipe).is_err());
}

#[test]
fn rubbish_is_refused_without_taking_memory() {
    let too_long = [&u32::MAX.to_le_bytes()[..], b"{}"].concat();
    let cut_off = [&MAX_MESSAGE.to_le_bytes()[..], b"{}"].concat();
    let no_json = [&3_u32.to_le_bytes()[..], b"abc"].concat();
    for bytes in [&too_long[..], &cut_off, &no_json, b"", b"ab"] {
        assert!(read_message::<FromPlugin>(&mut &*bytes).is_err(), "{bytes:?}");
    }
    let big = ToPlugin::Ask { id: 1, body: "x".repeat(MAX_MESSAGE as usize).into() };
    let mut pipe = Vec::new();
    assert_eq!(write_message(&mut pipe, &big).unwrap_err().kind(), io::ErrorKind::FileTooLarge);
    assert!(pipe.is_empty());
}
