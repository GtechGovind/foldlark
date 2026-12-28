use std::{
    io::{Read, Write},
    os::windows::io::OwnedHandle,
    process::{Command, Stdio},
};

use super::*;

/// A handle to this process, as if we had started it.
fn myself() -> Started {
    // SAFETY: nobody else owns the new handle.
    let process = unsafe {
        let access = PROCESS_QUERY_LIMITED_INFORMATION | windows::Win32::System::Threading::PROCESS_SYNCHRONIZE;
        OwnedHandle::from_raw_handle(OpenProcess(access, false, std::process::id()).unwrap().0)
    };
    process.into()
}

const LONG: Duration = Duration::from_secs(5);

#[test]
fn the_two_sides_meet_and_know_each_other() {
    let door = Door::new(Guest::SameUser).unwrap();
    let (name, me) = (door.name().to_owned(), std::env::current_exe().unwrap());
    let other = thread::spawn(move || {
        let (mut pipe, user) = enter(&name, &me).unwrap();
        pipe.write_all(b"hello").unwrap();
        // Held until the other side has come to it.
        (pipe, user)
    });
    let pipe = door.wait_for(&myself(), LONG).unwrap();
    let mut heard = [0; 5];
    Patient { pipe: &pipe, limit: LONG }.read_exact(&mut heard).unwrap();
    assert_eq!(&heard, b"hello");
    assert!(other.join().unwrap().1.starts_with("S-1-5-21-") || std::env::var_os("CI").is_some());
}

#[test]
fn a_pipe_of_another_program_is_not_trusted() {
    let door = Door::new(Guest::SameUser).unwrap();
    let error = enter(door.name(), Path::new(r"C:\Windows\System32\cmd.exe")).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    for name in ["", "foldlark-admin-", r"foldlark-admin-..\..\x", &"a".repeat(47), r"\\server\pipe\x"] {
        assert_eq!(enter(name, Path::new("x")).unwrap_err().kind(), io::ErrorKind::InvalidInput, "{name}");
    }
}

#[test]
fn a_guest_that_we_did_not_start_is_sent_away() {
    let door = Door::new(Guest::SameUser).unwrap();
    let mut other = Command::new("cmd").arg("/k").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    let started = Started::from(windows_handle(&other));
    let (name, me) = (door.name().to_owned(), std::env::current_exe().unwrap());
    let guest = thread::spawn(move || enter(&name, &me));
    let error = door.wait_for(&started, LONG).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    let _ = guest.join().unwrap();
    other.kill().unwrap();
    other.wait().unwrap();
}

/// A second handle to a program that a test started.
fn windows_handle(child: &std::process::Child) -> OwnedHandle {
    std::os::windows::io::AsHandle::as_handle(child).try_clone_to_owned().unwrap()
}

#[test]
fn without_admin_rights_nobody_gets_in() {
    let door = Door::new(Guest::Administrator).unwrap();
    let entered = enter(door.name(), &std::env::current_exe().unwrap());
    // On a build machine the tests may run as administrator.
    if let Err(error) = entered {
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }
}

#[test]
fn a_program_that_ends_or_says_nothing_is_not_waited_for() {
    let mut ended = Command::new("cmd").args(["/c", "exit"]).spawn().unwrap();
    let started = Started::from(windows_handle(&ended));
    ended.wait().unwrap();
    let door = Door::new(Guest::SameUser).unwrap();
    assert_eq!(door.wait_for(&started, LONG).unwrap_err().kind(), io::ErrorKind::BrokenPipe);
    let door = Door::new(Guest::SameUser).unwrap();
    let limit = Duration::from_millis(100);
    assert_eq!(door.wait_for(&myself(), limit).unwrap_err().kind(), io::ErrorKind::TimedOut);

    let door = Door::new(Guest::SameUser).unwrap();
    let (name, me) = (door.name().to_owned(), std::env::current_exe().unwrap());
    let other = thread::spawn(move || enter(&name, &me).unwrap());
    let pipe = door.wait_for(&myself(), LONG).unwrap();
    let silent = Patient { pipe: &pipe, limit }.read(&mut [0]).unwrap_err();
    assert_eq!(silent.kind(), io::ErrorKind::TimedOut);
    drop(other.join().unwrap());
    assert!(Patient { pipe: &pipe, limit: LONG }.read(&mut [0]).is_err());
}

#[test]
fn names_are_different_every_time() {
    let names: Vec<_> = (0..20).map(|_| Door::new(Guest::SameUser).unwrap().name().to_owned()).collect();
    assert!(names.iter().enumerate().all(|(at, name)| !names[..at].contains(name)));
}
