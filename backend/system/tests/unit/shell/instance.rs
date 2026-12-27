use super::*;
use std::sync::mpsc::channel;

fn name(test: &str) -> String {
    format!("test-{test}-{}", std::process::id())
}

#[test]
fn a_second_copy_hands_its_folder_over() {
    let app = name("hand-over");
    let Start::First(listener) = start_or_hand_over(&app, None) else { panic!("not the first") };
    let (sender, folders) = channel();
    let running = thread::spawn(move || {
        listener.run(&mut |request| {
            request.accept();
            sender.send(request.folder.clone()).unwrap();
            request.folder.is_some()
        });
    });
    // Not valid text, but a possible name in Windows.
    let folder = PathBuf::from(OsString::from_wide(&[0x43, 0x3A, 0x5C, 0xD800, 0x31]));
    assert!(matches!(start_or_hand_over(&app, Some(&folder)), Start::HandedOver));
    assert!(matches!(start_or_hand_over(&app, None), Start::HandedOver));
    running.join().unwrap();
    assert_eq!(folders.iter().collect::<Vec<_>>(), [Some(folder), None]);
}

#[test]
fn of_two_copies_started_together_only_one_stays() {
    for round in 0..20 {
        let app = name(&format!("together-{round}"));
        let start = |app: String| {
            thread::spawn(move || match start_or_hand_over(&app, Some(Path::new(r"C:\"))) {
                Start::First(listener) => {
                    listener.run(&mut |request| {
                        request.accept();
                        false
                    });
                    "first"
                }
                Start::HandedOver => "handed over",
                Start::NoAnswer => "no answer",
            })
        };
        let copies = [start(app.clone()), start(app)];
        let mut ended = copies.map(|copy| copy.join().unwrap());
        ended.sort_unstable();
        assert_eq!(ended, ["first", "handed over"]);
    }
}

#[test]
fn a_copy_that_does_not_answer_is_given_up_after_a_second() {
    let app = name("silent");
    let Start::First(_listener) = start_or_hand_over(&app, None) else { panic!("not the first") };
    let started = Instant::now();
    assert!(matches!(start_or_hand_over(&app, None), Start::NoAnswer));
    assert!(started.elapsed() < ANSWER_LIMIT + Duration::from_millis(500));
}

#[test]
fn only_this_user_owns_and_opens_the_pipe() {
    let user = User::current().unwrap();
    let name = user.pipe_name(&name("owner"));
    let _pipe = create_pipe(&name, &user).unwrap();
    let client = OpenOptions::new().read(true).write(true).open(&name).unwrap();
    assert!(user.owns(&client).unwrap());
    // S-1-1-0, everyone.
    let everyone = User { sid: vec![0x0100_0000_0000_0101, 0], session: 0 };
    assert!(!everyone.owns(&client).unwrap());
}

#[test]
fn a_message_that_makes_no_sense_is_refused() {
    for message in [&[][..], &[0, 1], &[1], &[1, 65], &[1, 65, 0, 66], &[2, 65, 0]] {
        assert_eq!(from_message(message), None, "{message:?}");
    }
    let folder = Path::new(r"C:\a");
    assert_eq!(from_message(&to_message(Some(folder))), Some(Some(folder.to_owned())));
    assert_eq!(from_message(&to_message(None)), Some(None));
}
