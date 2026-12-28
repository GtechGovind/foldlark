use std::path::PathBuf;

use super::{
    super::{
        Care, Signals, Work,
        fast::{Copied, copy},
        run_with,
        tests::{Temp, done, reasons, to},
        verify::tests::spoil_copy_of,
    },
    *,
};

const CARE: Care = Care { verify: true, exact: false, quiet: true };

fn go_on() -> Signals<'static> {
    Signals { stopped: &|| false, paused: &|| false }
}

/// Like a move to another drive, but within the temporary folder.
fn moved(from: &Path, place: &Path) -> Copied {
    copy(&[to(from, place, false)], CARE, true, go_on(), &mut |_| {}).unwrap()
}

#[test]
fn a_move_leaves_nothing_behind_and_keeps_the_dates() {
    let temp = Temp::new();
    temp.file("tree/deep/a.txt", "a");
    let protected = temp.file("tree/b.txt", "b");
    let mut rights = fs::metadata(&protected).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(&protected, rights).unwrap();
    temp.file("tree/empty.txt", "");
    let dates = |root: &str| {
        let date = |name: &str| fs::metadata(temp.path(root).join(name)).unwrap().modified().unwrap();
        ["", "deep", "deep/a.txt", "b.txt"].map(date)
    };
    let before = dates("tree");
    assert_eq!(moved(&temp.path("tree"), &temp.path("new")).outcomes, [done(&temp.path("new"))]);
    assert_eq!(dates("new"), before);
    assert_eq!(fs::read_to_string(temp.path("new/deep/a.txt")).unwrap(), "a");
    assert!(!temp.path("tree").exists());
    remove(&temp.path("new/b.txt")).unwrap();
}

#[test]
fn a_bad_copy_is_removed_and_its_original_stays() {
    let temp = Temp::new();
    let (bad, good) = (temp.file("tree/bad.txt", "bad"), temp.file("tree/good.txt", "good"));
    spoil_copy_of(&bad);
    let ended = moved(&temp.path("tree"), &temp.path("new"));
    assert_eq!(reasons(&ended.outcomes), [Some(OperationError::VerifyFailed)]);
    let inside = &ended.inside[0];
    assert_eq!(
        (&inside.from, &inside.to, inside.reason),
        (&bad, &temp.path("new/bad.txt"), OperationError::VerifyFailed)
    );
    assert_eq!(fs::read_to_string(&bad).unwrap(), "bad");
    assert!(!good.exists());
    let there: Vec<_> = fs::read_dir(temp.path("new")).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(there, ["good.txt"]);

    // The same for a copy of one file, also in place of another one.
    let old = temp.file("old.txt", "old");
    for replace in [false, true] {
        spoil_copy_of(&bad);
        let place = if replace { old.clone() } else { temp.path("copy.txt") };
        let ended = run_with(Work::Copy(&[to(&bad, &place, replace)]), CARE, go_on(), &mut |_| {}).unwrap();
        assert_eq!(reasons(&ended.outcomes), [Some(OperationError::VerifyFailed)]);
    }
    assert_eq!((fs::read_to_string(&old).unwrap(), temp.path("copy.txt").exists()), ("old".into(), false));
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 3);
}

#[test]
fn a_file_that_someone_writes_to_is_not_moved() {
    let temp = Temp::new();
    let (busy, free) = (temp.file("tree/busy.txt", "busy"), temp.file("tree/free.txt", "free"));
    let writer = File::options().append(true).open(&busy).unwrap();
    let ended = moved(&temp.path("tree"), &temp.path("new"));
    assert_eq!(reasons(&ended.outcomes), [Some(OperationError::InUse)]);
    assert!(busy.exists() && !free.exists() && !temp.path("new/busy.txt").exists());
    drop(writer);
    assert_eq!(moved(&busy, &temp.path("new/busy.txt")).outcomes, [done(&temp.path("new/busy.txt"))]);
}

#[test]
fn a_file_that_cannot_be_removed_is_not_moved_at_all() {
    let temp = Temp::new();
    let file = temp.file("a.txt", "a");
    // Someone reads it and does not let it go.
    let reader = File::options().read(true).share_mode(FILE_SHARE_READ.0).open(&file).unwrap();
    assert_eq!(reasons(&moved(&file, &temp.path("b.txt")).outcomes), [Some(OperationError::InUse)]);
    drop(reader);
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
}

#[test]
fn a_stopped_move_has_every_file_in_exactly_one_place() {
    let temp = Temp::new();
    for number in 0..300 {
        temp.file(&format!("tree/{number}.txt"), &number.to_string());
    }
    let looks = std::cell::Cell::new(0);
    let stopped = || looks.replace(looks.get() + 1) > 2;
    let signals = Signals { stopped: &stopped, paused: &|| false };
    let list = [to(&temp.path("tree"), &temp.path("new"), false)];
    copy(&list, CARE, true, signals, &mut |_| {}).unwrap();
    for number in 0..300 {
        let places = ["tree", "new"].map(|root| temp.path(root).join(format!("{number}.txt")));
        let there: Vec<_> = places.iter().filter_map(|path| fs::read_to_string(path).ok()).collect();
        assert_eq!(there, [number.to_string()]);
    }
}

#[test]
fn a_real_move_to_another_drive_goes_this_way() {
    let temp = Temp::new();
    // The build folder is on another drive on some PCs. On the others there is nothing to test here.
    let far: PathBuf = std::env::current_exe().unwrap().with_file_name(format!("move-{}", std::process::id()));
    let item = to(&temp.path("tree"), &far, false);
    if !is_between_drives(&item) {
        return;
    }
    let bad = temp.file("tree/bad.txt", "bad");
    temp.file("tree/good.txt", "good");
    spoil_copy_of(&bad);
    let ended = run_with(Work::Move(&[item]), CARE, go_on(), &mut |_| {}).unwrap();
    let copied = fs::read_to_string(far.join("good.txt"));
    fs::remove_dir_all(&far).unwrap();
    assert_eq!(reasons(&ended.outcomes), [Some(OperationError::VerifyFailed)]);
    assert_eq!((copied.unwrap(), fs::read_to_string(&bad).unwrap()), ("good".into(), "bad".into()));
}

/// Windows' engine would make an empty folder of the link and call that done.
#[test]
fn a_link_to_a_folder_stays_and_is_named() {
    let temp = Temp::new();
    let keep = temp.file("outside/keep.txt", "keep");
    // The program is on another drive than the temporary folder on some PCs only.
    let far = std::env::current_exe().unwrap().with_file_name(format!("foldlark-far-{}", std::process::id()));
    let places = [temp.path("new"), far];
    for place in places.iter().filter(|place| place.starts_with(&temp.0) || is_between_drives(&to(&keep, place, false)))
    {
        for care in [Care::default(), CARE] {
            for is_top in [false, true] {
                temp.file("tree/deep/a.txt", "a");
                let from = temp.path(if is_top { "link" } else { "tree" });
                let link = if is_top { from.clone() } else { temp.path("tree").join("deep").join("link") };
                let mut made = std::process::Command::new("cmd");
                let made = made.args(["/C", "mklink", "/J"]).arg(&link).arg(temp.path("outside")).output();
                assert!(made.unwrap().status.success());
                let list = [to(&from, place, false)];
                let ended = if place.starts_with(&temp.0) {
                    copy(&list, care, true, go_on(), &mut |_| {}).unwrap()
                } else {
                    run_with(Work::Move(&list), care, go_on(), &mut |_| {}).unwrap()
                };
                assert_eq!(reasons(&ended.outcomes), [Some(OperationError::LinkStays)]);
                assert_eq!(fs::read_to_string(link.join("keep.txt")).unwrap(), "keep");
                assert_eq!(place.join("deep/a.txt").exists(), !is_top);
                assert!(fs::symlink_metadata(place.join("deep/link")).is_err());
                if !is_top {
                    assert_eq!(ended.inside[0].from, link);
                    assert!(!temp.path("tree/deep/a.txt").exists());
                    fs::remove_dir_all(place).unwrap();
                }
                fs::remove_dir(link).unwrap();
            }
        }
    }
    assert_eq!(fs::read_to_string(keep).unwrap(), "keep");
}
