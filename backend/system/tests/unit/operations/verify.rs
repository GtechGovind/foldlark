use std::{path::PathBuf, sync::Mutex};

use super::{super::tests::Temp, *};

static SPOILED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The next copy of `from` gets a wrong byte, as from a bad drive.
pub fn spoil_copy_of(from: &Path) {
    SPOILED.lock().unwrap().push(crate::folders::long_path(from).unwrap());
}

pub fn spoil(from: &Path, copy: &Path) {
    let mut spoiled = SPOILED.lock().unwrap();
    if let Some(at) = spoiled.iter().position(|path| path == from) {
        spoiled.remove(at);
        let date = fs::metadata(copy).unwrap().modified().unwrap();
        let mut content = fs::read(copy).unwrap();
        *content.last_mut().unwrap() ^= 1;
        fs::write(copy, content).unwrap();
        File::options().write(true).open(copy).unwrap().set_modified(date).unwrap();
    }
}

fn check(from: &Path, copy: &Path) -> (Result<(), OperationError>, i64) {
    let bytes = std::cell::Cell::new(0);
    let result = compare(from, copy, &Gate::default(), &|more| bytes.set(bytes.get() + more));
    (result, bytes.get())
}

#[test]
fn one_wrong_byte_is_found_wherever_it_is() {
    let temp = Temp::new();
    for size in [0, 1, BLOCK, PIECE - 1, PIECE, PIECE + 1, 2 * PIECE + 77] {
        let content: Vec<u8> = (0..size).map(|at| (at % 251) as u8).collect();
        let (from, copy) = (temp.path("from"), temp.path("copy"));
        fs::write(&from, &content).unwrap();
        fs::copy(&from, &copy).unwrap();
        assert_eq!(check(&from, &copy), (Ok(()), size as i64));
        for at in [0, size / 2, size.saturating_sub(1)].into_iter().filter(|at| *at < size) {
            let mut wrong = content.clone();
            wrong[at] ^= 1;
            fs::write(&copy, wrong).unwrap();
            let date = fs::metadata(&from).unwrap().modified().unwrap();
            File::options().write(true).open(&copy).unwrap().set_modified(date).unwrap();
            assert_eq!(check(&from, &copy).0, Err(OperationError::VerifyFailed), "{at} of {size}");
        }
    }
    // Shorter and longer copies too.
    fs::write(temp.path("from"), "text").unwrap();
    for wrong in ["", "tex", "text."] {
        fs::write(temp.path("copy"), wrong).unwrap();
        assert!(check(&temp.path("from"), &temp.path("copy")).0.is_err());
    }
}

#[test]
fn an_original_that_someone_wrote_to_is_not_called_a_bad_copy() {
    let temp = Temp::new();
    let (from, copy) = (temp.file("from", "new"), temp.file("copy", "old"));
    let old = std::time::SystemTime::now() - Duration::from_secs(100);
    File::options().write(true).open(&copy).unwrap().set_modified(old).unwrap();
    assert_eq!(check(&from, &copy).0, Err(OperationError::InUse));
}

#[test]
fn a_stop_ends_it() {
    let temp = Temp::new();
    let (from, gate) = (temp.file("from", "a"), Gate::default());
    gate.stop();
    assert_eq!(compare(&from, &from, &gate, &|_| {}), Err(OperationError::Cancelled));
}
