use super::*;

#[test]
fn a_message_that_makes_no_sense_is_refused() {
    let with = |kind: u8, text: &[u8]| [&[kind][..], &[0; 8], text].concat();
    let units = |text: &str| text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
    let long = units(&format!("{}\0", "a".repeat(MAX_NAME + 1)));
    let wrong = [
        vec![],
        vec![0],
        vec![1; 8],
        with(0, &[1]),
        with(1, &[]),
        with(1, &[65]),
        with(2, &[65, 0, 66]),
        with(3, &[65, 0]),
        // No path, a place that does not exist, and a mark that is neither yes nor no.
        with(4, &[]),
        with(4, &[0, 0]),
        with(4, &[3, 0, 65, 0]),
        with(4, &[0, 2, 65, 0]),
        // No name, one without an end, and one that is too long.
        with(5, &[]),
        with(5, &[0, 0]),
        with(5, &units("delete")),
        with(5, &long),
        with(6, &[65, 0]),
        with(7, &[]),
    ];
    for message in wrong {
        assert_eq!(from_message(&message), None, "{message:?}");
    }
}

#[test]
fn every_question_arrives_as_it_was_asked() {
    let odd = PathBuf::from(OsString::from_wide(&[0x43, 0x3A, 0x5C, 0xD800, 0x31]));
    let mut asks = vec![Ask::Window, Ask::Ready, Ask::Import, Ask::Folder(r"C:\a".into()), Ask::Select(odd.clone())];
    for place in PLACES {
        asks.push(Ask::OpenIn { path: odd.clone(), select: place == Where::Tab, place });
    }
    asks.push(Ask::Run { action: "delete".into(), on: None });
    asks.push(Ask::Run { action: "a".repeat(MAX_NAME), on: Some(OsString::from("a".repeat(32_767)).into()) });
    for ask in asks {
        let message = to_message(&ask, 7);
        assert!(message.len() <= MAX_MESSAGE);
        assert_eq!(from_message(&message), Some((ask, 7)));
    }
}

/// Copies of the first version are on people's computers, so what they say and hear never changes.
#[test]
fn the_first_kinds_stay_as_they_were() {
    let message = |ask| to_message(&ask, 0x0102);
    assert_eq!(message(Ask::Window), [0, 2, 1, 0, 0, 0, 0, 0, 0]);
    assert_eq!(message(Ask::Ready), [3, 2, 1, 0, 0, 0, 0, 0, 0]);
    assert_eq!(message(Ask::Folder("a".into())), [1, 2, 1, 0, 0, 0, 0, 0, 0, 97, 0]);
    assert_eq!(message(Ask::Select("a".into())), [2, 2, 1, 0, 0, 0, 0, 0, 0, 97, 0]);
    assert_eq!((Answer::Taken.to_bytes(), Answer::Leaving.to_bytes()), (vec![1], vec![2]));
}

#[test]
fn answers_arrive_as_they_were_given() {
    for answer in [Answer::Taken, Answer::Leaving, Answer::Refused("nothing_selected".into())] {
        assert_eq!(Answer::from_bytes(&answer.to_bytes()), Some(answer));
    }
    assert_eq!(Answer::from_bytes(&[]), None);
    assert_eq!(Answer::from_bytes(&[9]), Some(Answer::Taken));
    assert!(Answer::Refused("a".repeat(1000)).to_bytes().len() <= MAX_ANSWER);
}
