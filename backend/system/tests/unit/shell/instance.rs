use super::*;
use std::sync::mpsc::channel;

fn name(test: &str) -> String {
    format!("test-{test}-{}", std::process::id())
}

#[test]
fn a_second_copy_hands_its_folder_over() {
    let app = name("hand-over");
    let Start::First(listener) = start_or_hand_over(&app, &Ask::Window) else { panic!("not the first") };
    let (sender, folders) = channel();
    let running = thread::spawn(move || {
        listener.run(&mut |request| {
            request.accept();
            sender.send(request.ask.clone()).unwrap();
            !request.newer && request.ask != Ask::Window
        });
    });
    // Not valid text, but a possible name in Windows.
    let folder = PathBuf::from(OsString::from_wide(&[0x43, 0x3A, 0x5C, 0xD800, 0x31]));
    assert!(matches!(start_or_hand_over(&app, &Ask::Folder(folder.clone())), Start::HandedOver));
    assert!(matches!(start_or_hand_over(&app, &Ask::Window), Start::HandedOver));
    running.join().unwrap();
    assert_eq!(folders.iter().collect::<Vec<_>>(), [Ask::Folder(folder), Ask::Window]);
}

#[test]
fn of_two_copies_started_together_only_one_stays() {
    for round in 0..20 {
        let app = name(&format!("together-{round}"));
        let start = |app: String| {
            thread::spawn(move || match start_or_hand_over(&app, &Ask::Folder(r"C:\".into())) {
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
    let Start::First(_listener) = start_or_hand_over(&app, &Ask::Window) else { panic!("not the first") };
    let started = Instant::now();
    assert!(matches!(start_or_hand_over(&app, &Ask::Window), Start::NoAnswer));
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
fn a_newer_program_starts_once_the_old_one_has_ended() {
    let app = name("newer");
    let Start::First(old) = start_as(&app, &Ask::Ready, 5) else { panic!("not the first") };
    let (sender, asked) = channel();
    let running = thread::spawn(move || {
        let kept = old.run(&mut |request| {
            sender.send((request.ask.clone(), request.newer)).unwrap();
            if request.newer {
                request.leave()
            } else {
                request.accept()
            }
            true
        });
        // Saving the data takes a moment.
        thread::sleep(Duration::from_millis(100));
        sender.send((Ask::Ready, false)).unwrap();
        drop(kept.unwrap());
    });
    // The same program, or an older one, hands over.
    assert!(matches!(start_as(&app, &Ask::Ready, 5), Start::HandedOver));
    let item = Ask::Select(r"C:\a.txt".into());
    assert!(matches!(start_as(&app, &item, 4), Start::HandedOver));
    assert!(matches!(start_as(&app, &Ask::Window, 6), Start::First(_)));
    let asked: Vec<_> = asked.try_iter().collect();
    assert_eq!(asked, [(Ask::Ready, false), (item, false), (Ask::Window, true), (Ask::Ready, false)]);
    running.join().unwrap();
}

#[test]
fn a_message_that_makes_no_sense_is_refused() {
    let with = |kind: u8, path: &[u8]| [&[kind][..], &[0; 8], path].concat();
    let wrong = [vec![], vec![0], vec![1; 8], with(0, &[1]), with(1, &[]), with(1, &[65]), with(2, &[65, 0, 66])];
    for message in wrong.into_iter().chain([with(3, &[65, 0]), with(4, &[65, 0]), with(5, &[])]) {
        assert_eq!(from_message(&message), None, "{message:?}");
    }
    for ask in [Ask::Window, Ask::Ready, Ask::Import, Ask::Folder(r"C:\a".into()), Ask::Select(r"C:\a".into())] {
        assert_eq!(from_message(&to_message(&ask, 7)), Some((ask, 7)));
    }
}
