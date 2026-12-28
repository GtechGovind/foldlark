use super::*;
use std::{ffi::OsString, fs::OpenOptions, os::windows::ffi::OsStringExt, path::PathBuf, sync::mpsc::channel};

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
            assert!(request.accept());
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
                        assert!(request.accept());
                        false
                    });
                    "first"
                }
                Start::HandedOver => "handed over",
                Start::NoAnswer | Start::NoPipe => "no answer",
            })
        };
        let copies = [start(app.clone()), start(app)];
        let mut ended = copies.map(|copy| copy.join().unwrap());
        ended.sort_unstable();
        assert_eq!(ended, ["first", "handed over"]);
    }
}

#[test]
fn a_stuck_copy_is_given_up_after_a_while() {
    let app = name("silent");
    let Start::First(_listener) = start_or_hand_over(&app, &Ask::Window) else { panic!("not the first") };
    let started = Instant::now();
    assert!(matches!(start_or_hand_over(&app, &Ask::Window), Start::NoAnswer));
    assert!(started.elapsed() < START_LIMIT + Duration::from_millis(500));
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
                assert!(request.leave())
            } else {
                assert!(request.accept())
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

/// A running copy that answers each question with `answer`, until it is asked for a window.
fn running(app: &str, answer: impl Fn(&Request) + Send + 'static) -> thread::JoinHandle<()> {
    let Start::First(listener) = start_or_hand_over(app, &Ask::Ready) else { panic!("not the first") };
    thread::spawn(move || {
        listener.run(&mut |request| {
            answer(&request);
            request.ask != Ask::Window
        });
    })
}

#[test]
fn a_command_hears_what_became_of_its_question() {
    let app = name("command");
    let run = Ask::Run { action: "delete".into(), on: None };
    assert_eq!(hand_over(&app, &run), HandedOver::NotRunning);
    let copy = running(&app, |request| {
        // A command never makes the running copy end, however old that is.
        assert!(!request.newer);
        match &request.ask {
            Ask::Run { .. } => request.refuse("nothing_selected"),
            _ => assert!(request.accept()),
        }
    });
    assert_eq!(hand_over(&app, &run), HandedOver::Refused("nothing_selected".into()));
    let beside = Ask::OpenIn { path: r"C:\a b".into(), select: false, place: Where::OtherPane };
    assert_eq!(hand_over(&app, &beside), HandedOver::Taken);
    assert_eq!(hand_over(&app, &Ask::Window), HandedOver::Taken);
    copy.join().unwrap();
}

#[test]
fn an_answer_that_comes_too_late_is_not_given() {
    let app = name("late");
    let (sender, accepted) = channel();
    let run = Ask::Run { action: "delete".into(), on: None };
    let Start::First(listener) = start_or_hand_over(&app, &Ask::Ready) else { panic!("not the first") };
    let mut asked = None;
    let command = thread::spawn(move || hand_over(&app, &run));
    let ended = thread::spawn(move || {
        listener.run(&mut |request| {
            asked = Some(request);
            false
        });
        sender.send(asked.unwrap().accept()).unwrap();
    });
    assert_eq!(command.join().unwrap(), HandedOver::Silent);
    ended.join().unwrap();
    assert!(!accepted.recv().unwrap(), "it would be done although the command says that it was not");
}

/// Older copies know only the first kinds. They hang up without an answer.
#[test]
fn a_question_the_other_side_does_not_know_is_refused_at_once() {
    let app = name("other-version");
    let copy = running(&app, |request| _ = request.accept());
    let user = User::current().unwrap();
    let mut from_a_newer_program = to_message(&Ask::Ready, 0);
    from_a_newer_program[0] = 200;
    let started = Instant::now();
    let answer = send(&user.pipe_name(&app), &user, &from_a_newer_program, ANSWER_LIMIT);
    assert!(answer.is_err() || answer.is_ok_and(|answer| answer.is_empty()));
    assert!(started.elapsed() < ANSWER_LIMIT);
    // It goes on listening afterwards.
    assert_eq!(hand_over(&app, &Ask::Window), HandedOver::Taken);
    copy.join().unwrap();
}

/// The window of the first copy is not there yet, or hangs. A second app would write to the same files.
#[test]
fn a_start_never_waits_for_the_window() {
    let app = name("busy");
    let Start::First(listener) = start_or_hand_over(&app, &Ask::Window) else { panic!("not the first") };
    let (sender, requests) = channel();
    let running = thread::spawn(move || listener.run(&mut |request| sender.send(request).is_ok()));
    let asks = [Ask::Folder(r"C:\a".into()), Ask::Folder(r"C:\b".into())];
    for ask in &asks {
        assert!(matches!(start_or_hand_over(&app, ask), Start::HandedOver));
    }
    // Both open later, each once.
    let waiting: Vec<_> = requests.iter().take(2).collect();
    assert!(waiting.iter().all(Request::accept));
    assert_eq!(waiting.into_iter().map(|request| request.ask).collect::<Vec<_>>(), asks);
    drop(requests);
    assert!(matches!(start_or_hand_over(&app, &Ask::Window), Start::HandedOver));
    running.join().unwrap();
}

#[test]
fn whoever_is_gone_or_says_nothing_holds_nobody_up() {
    let app = name("gone");
    let user = User::current().unwrap();
    let Start::First(listener) = start_or_hand_over(&app, &Ask::Window) else { panic!("not the first") };
    let open = || OpenOptions::new().read(true).write(true).open(user.pipe_name(&app));
    let mut gone = open().unwrap();
    gone.write_all(&to_message(&Ask::Folder(r"C:\gone".into()), 1)).unwrap();
    drop(gone);
    let (sender, asked) = channel();
    let running = thread::spawn(move || {
        listener.run(&mut |request| {
            sender.send(request.ask.clone()).unwrap();
            false
        });
    });
    // The pipe takes the next one when it is done with the first.
    let started = Instant::now();
    let _silent = loop {
        match open() {
            Ok(pipe) => break pipe,
            Err(_) => assert!(started.elapsed() < START_LIMIT),
        }
        thread::sleep(LOOK_AGAIN);
    };
    assert!(matches!(start_or_hand_over(&app, &Ask::Window), Start::HandedOver));
    running.join().unwrap();
    assert_eq!(asked.iter().collect::<Vec<_>>(), [Ask::Window]);
}

#[test]
fn a_start_while_the_app_ends_waits_for_the_end() {
    let app = name("ending");
    let Start::First(listener) = start_or_hand_over(&app, &Ask::Window) else { panic!("not the first") };
    listener.ending().store(true, Ordering::Relaxed);
    let (sender, ended) = channel();
    let running = thread::spawn(move || {
        let kept = listener.run(&mut |_| panic!("the app is ending"));
        // Saving the data takes a moment.
        thread::sleep(Duration::from_millis(100));
        sender.send(()).unwrap();
        drop(kept.unwrap());
    });
    assert!(matches!(start_or_hand_over(&app, &Ask::Window), Start::First(_)));
    ended.try_recv().unwrap();
    running.join().unwrap();
}
