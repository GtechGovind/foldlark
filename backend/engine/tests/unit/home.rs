//! Tests for `home.rs`.

use super::*;
use std::{
    fs,
    sync::atomic::{AtomicU32, Ordering},
};

/// A fresh folder under the system temp folder that removes itself.
struct TestFolder(PathBuf);

impl TestFolder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("engine-home-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn home(&self) -> Home {
        Home::new(&Shared::new(&self.0.join("data")))
    }

    fn file(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "test").unwrap();
        path
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        // A worker may hold the database for another moment.
        for _ in 0..200 {
            if fs::remove_dir_all(&self.0).is_ok() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

fn opened(path: &Path, minutes_ago: u64) -> Use {
    let time = SystemTime::now() - Duration::from_secs(minutes_ago * 60);
    Use { path: path.into(), kind: ItemKind::File, action: UseAction::Opened, time, app: None }
}

fn nothing_new(_: &Home, _: &[Use], _: &NamedApps, _: &Cancel) -> FromWindows {
    FromWindows::default()
}

fn events(home: &Home, ask: Ask) -> Vec<HomeEvent> {
    let home = home.clone();
    let running = Running::start("test", move |events, cancel| home.send_pages(events, cancel, ask)).unwrap();
    std::iter::from_fn(|| running.next_blocking()).collect()
}

/// Both pages of Home, without asking Windows.
fn pages(home: &Home) -> Vec<Page> {
    let page = |event| match event {
        HomeEvent::Page(page) => page,
        HomeEvent::Failed(code) => panic!("{code}"),
    };
    events(home, nothing_new).into_iter().map(page).collect()
}

fn remember(home: &Home, uses: &[Use]) {
    home.shared.with_store(|store| uses.iter().try_for_each(|one| store.add_use(one))).unwrap().unwrap();
}

fn finish(running: io::Result<Running<&'static str>>) {
    assert_eq!(running.unwrap().next_blocking(), None);
}

fn files(page: &Page) -> Vec<&Path> {
    page.files.iter().map(|file| file.path.as_path()).collect()
}

#[test]
fn home_is_ranked_from_our_own_history_and_deleted_files_are_left_out() {
    let folder = TestFolder::new();
    let (new, old) = (folder.file("new.txt"), folder.file("old.txt"));
    let home = folder.home();
    assert_eq!(files(&pages(&home)[0]), Vec::<&Path>::new());
    remember(&home, &[opened(&old, 60), opened(&new, 5), opened(&folder.0.join("deleted.txt"), 1)]);
    let pages = pages(&home);
    assert_eq!(pages.iter().map(|page| page.is_complete).collect::<Vec<_>>(), [false, true]);
    for page in &pages {
        assert_eq!(files(page), [new.as_path(), &old]);
        assert!(page.files[0].used.is_some());
    }
    // The folder that holds them is suggested too, though it was never opened itself.
    // All three were used, so the count is true although one is deleted now.
    assert_eq!(pages[0].folders[0].reason, Reason::FilesUsedInside(3));
}

#[test]
fn opening_something_is_remembered_after_a_restart() {
    let folder = TestFolder::new();
    let file = folder.file("a.txt");
    let home = folder.home();
    home.opened(&file, false);
    let started = Instant::now();
    while files(&pages(&home)[1]).is_empty() {
        assert!(started.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(files(&pages(&folder.home())[0]), [&file]);
}

#[test]
fn an_app_started_from_here_is_suggested() {
    let folder = TestFolder::new();
    let home = folder.home();
    let app = (AppUse { id: "App.One".into(), last_used: None }, "One".to_owned());
    home.memory().apps = Some((Instant::now(), vec![app]));
    home.started("App.One");
    let started = Instant::now();
    // Nothing is known of this app but our own note, also after asking Windows.
    while pages(&home)[0].apps.is_empty() {
        assert!(started.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(20));
    }
    let last = events(&home, Home::ask_windows).pop();
    assert!(matches!(last, Some(HomeEvent::Page(page)) if page.apps[0].name == "One"));
}

#[test]
fn what_windows_knows_is_shown_at_once_the_next_time() {
    fn windows(_: &Home, history: &[Use], _: &NamedApps, _: &Cancel) -> FromWindows {
        let app = |name: &str| (AppUse { id: name.into(), last_used: Some(SystemTime::now()) }, name.to_owned());
        FromWindows { recent: Some(history.to_vec()), apps: Some(vec![app("App.One")]) }
    }
    let folder = TestFolder::new();
    remember(&folder.home(), &[opened(&folder.file("a.txt"), 5)]);
    let first = events(&folder.home(), windows);
    let HomeEvent::Page(page) = &first[1] else { panic!() };
    assert_eq!(page.apps[0].name, "App.One");
    let again = pages(&folder.home());
    assert_eq!((&again[0].apps, &again[0].files), (&page.apps, &page.files));
}

#[test]
fn a_hidden_item_is_gone_from_the_next_page_and_can_come_back() {
    let folder = TestFolder::new();
    let (text, pdf, inside) = (folder.file("a.txt"), folder.file("b.pdf"), folder.file("private/c.txt"));
    let home = folder.home();
    remember(&home, &[opened(&text, 1), opened(&pdf, 2), opened(&inside, 3)]);
    pages(&home);
    let rules = [
        (Never::Item(text.clone()), vec![&pdf, &inside]),
        (Never::FileType("PDF".into()), vec![&text, &inside]),
        (Never::Folder(folder.0.join("private")), vec![&text, &pdf]),
    ];
    for (rule, left) in rules {
        let saving = home.never_suggest(rule.clone());
        // Not waiting for the disk: the rule counts already.
        for page in pages(&home) {
            assert_eq!(files(&page), left);
            assert!(page.folders.iter().all(|one| !hides(&rule, &one.path, ItemKind::Folder)));
        }
        finish(saving);
        assert_eq!(files(&pages(&folder.home())[0]), left, "the rule must survive a restart");
        finish(home.suggest_again(&rule));
        assert_eq!(pages(&home)[0].files.len(), 3);
    }
}

#[test]
fn pins_keep_their_order_and_everyone_hears_of_changes() {
    let folder = TestFolder::new();
    let paths = [folder.file("a.txt"), folder.file("inside/b.txt"), folder.0.join("inside")];
    let home = folder.home();
    let listener = home.watch_pins();
    assert_eq!(listener.recv_blocking().unwrap(), []);
    for path in &paths {
        finish(home.pin(path));
    }
    finish(home.pin(Path::new(&paths[0].to_string_lossy().to_uppercase())));
    let order = |pins: &[Pin]| pins.iter().map(|pin| pin.path.clone()).collect::<Vec<_>>();
    assert_eq!(order(&home.pins()), paths);
    assert_eq!(home.pins()[2].kind, ItemKind::Folder);
    finish(home.move_pin(&paths[2], 0));
    finish(home.move_pin(&paths[0], 99));
    let wanted = [paths[2].clone(), paths[1].clone(), paths[0].clone()];
    assert_eq!(order(&home.pins()), wanted);
    let mut last = Vec::new();
    while let Ok(pins) = listener.try_recv() {
        last = pins;
    }
    assert_eq!(order(&last), wanted);

    let again = folder.home();
    assert_eq!(order(&again.watch_pins().recv_blocking().unwrap()), wanted);
    finish(again.unpin(&paths[1]));
    assert_eq!(order(&again.pins()), [paths[2].clone(), paths[0].clone()]);
}

#[test]
fn a_pin_that_cannot_be_reached_stays_and_says_so() {
    let folder = TestFolder::new();
    let gone = folder.file("gone.txt");
    let home = folder.home();
    finish(home.pin(&gone));
    finish(home.pin(Path::new(r"\\no-such-server.invalid\share")));
    fs::remove_file(&gone).unwrap();
    pages(&home);
    // Windows needs a moment to give up on a name nobody has, and may then say it is gone.
    assert_eq!(home.pins().len(), 2);
    assert!(home.pins().iter().all(|pin| pin.state != PinState::Ready));
}

#[test]
fn a_file_changed_after_opening_counts_as_edited() {
    let folder = TestFolder::new();
    let (edited, read, hidden) = (folder.file("a.txt"), folder.file("b.txt"), folder.file("c.txt"));
    let home = folder.home();
    home.load().unwrap();
    finish(home.never_suggest(Never::Item(hidden.clone())));
    let read = Use { time: SystemTime::now() + Duration::from_secs(60), ..opened(&read, 0) };
    let saved = folder.file("d.txt");
    let changed = fs::metadata(&saved).unwrap().modified().unwrap();
    let saved = Use { time: changed - Duration::from_millis(900), ..opened(&saved, 0) };
    let uses = [opened(&edited, 9), opened(&hidden, 9), read, saved];
    let found = home.find_edits(uses.iter(), &Cancel::default());
    assert_eq!(found.iter().map(|one| (&one.path, one.action)).collect::<Vec<_>>(), [(&edited, UseAction::Edited)]);
}

#[test]
fn nothing_is_suggested_or_saved_when_the_choices_cannot_be_read() {
    let folder = TestFolder::new();
    // A folder where the database should be cannot be opened as one.
    fs::create_dir_all(folder.0.join("data").join("app.db")).unwrap();
    let home = folder.home();
    assert!(matches!(events(&home, nothing_new)[..], [HomeEvent::Failed(_)]));
    assert!(home.pin(&folder.0).unwrap().next_blocking().is_some());
    assert_eq!(home.pins(), []);
}

#[test]
fn a_long_history_does_not_slow_the_first_page() {
    let folder = TestFolder::new();
    let file = folder.file("a.txt");
    let home = folder.home();
    home.load().unwrap();
    let mut history = vec![opened(&file, 1)];
    history.extend((0..20_000).map(|number| opened(&folder.0.join(format!("Deleted {}.txt", number % 5)), 5)));
    for number in 0..11 {
        history.push(opened(&folder.file(&format!("{number}.txt")), 1));
    }
    let started = Instant::now();
    let page = home.rank(&history, &[], &Vec::new(), false, &Cancel::default()).unwrap();
    assert_eq!(page.files.len(), 12);
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn hides_agrees_with_the_ranking() {
    let paths = [r"C:\A\b.TXT", r"\\?\c:\a\B.txt", r"C:\ab\c.pdf", r"\\?\UNC\nas\Share\d.pdf"];
    let rules = [
        Never::Item(r"c:/a/b.txt".into()),
        Never::Folder(r"C:\A\".into()),
        Never::Folder(r"\\NAS\share".into()),
        Never::Folder("".into()),
        Never::FileType(".PDF".into()),
        Never::App("C:".into()),
    ];
    for rule in rules {
        let mut never = NeverSuggest::default();
        never.add(rule.clone());
        for path in paths {
            let now = SystemTime::now();
            let history = [opened(Path::new(path), 1)];
            let known = Known {
                history: &history,
                windows_recent: &[],
                pins: &[],
                apps: &[],
                never: &never,
                fits: None,
                now,
                today_started: now,
            };
            let is_ranked = !rank(&known, &|_| true, &|| false).unwrap().files.is_empty();
            assert_eq!(hides(&rule, Path::new(path), ItemKind::File), !is_ranked, "{rule:?} {path}");
        }
    }
}

#[test]
fn a_plugged_in_drive_shows_its_newest_files_and_what_was_used_together_is_offered() {
    let folder = TestFolder::new();
    let (one, two) = (folder.file("work/one.txt"), folder.file("work/two.txt"));
    folder.file("card/DCIM/photo.jpg");
    folder.file("card/hidden/secret.txt");
    let (home, card) = (folder.home(), folder.0.join("card"));
    remember(&home, &[opened(&one, 9), opened(&two, 5), opened(&card.join("DCIM/photo.jpg"), 60 * 24 * 9)]);
    assert_eq!(home.never_suggest(Never::Folder(card.join("hidden"))).unwrap().next_blocking(), None);
    home.plugged_in(vec![card.clone()]);
    let page = pages(&home).remove(1);
    let group = page.together.iter().find(|group| group.project.is_some()).unwrap();
    assert_eq!((group.project.as_deref(), &group.files), (one.parent(), &vec![two, one.clone()]));
    let photo = page.files.iter().find(|file| file.path.ends_with("photo.jpg")).unwrap();
    assert_eq!(photo.reason, Reason::OnThisDevice(card.clone()));
    // What the user hid is not shown, however new it is.
    let newest = home.newest_on(card).unwrap().next_blocking().unwrap();
    assert_eq!(newest.iter().map(|file| file.path.file_name().unwrap()).collect::<Vec<_>>(), ["photo.jpg"]);
}

#[test]
fn the_real_windows_lists_make_a_page_and_stopping_works() {
    // Only numbers, because the names are the user's own.
    let folder = TestFolder::new();
    let running = folder.home().page().unwrap();
    let count = std::iter::from_fn(|| running.next_blocking()).count();
    assert_eq!(count, 2);
    drop(folder.home().page().unwrap());
}

#[test]
fn pins_stay_together_in_their_groups() {
    let folder = TestFolder::new();
    let paths = ["a", "b", "c", "d"].map(|name| folder.file(name));
    let home = folder.home();
    for path in &paths {
        finish(home.pin(path));
    }
    let shown = |home: &Home| -> Vec<String> {
        let name = |pin: &Pin| pin.path.file_name().unwrap().to_string_lossy().into_owned();
        home.pins().iter().map(|pin| format!("{}{}", pin.group.as_deref().unwrap_or(""), name(pin))).collect()
    };
    finish(home.group_pin(&paths[0], Some("W-".into())));
    finish(home.group_pin(&paths[2], Some("W-".into())));
    assert_eq!(shown(&home), ["b", "d", "W-a", "W-c"]);
    // A pin joins the group it is dropped in, and leaves it the same way.
    finish(home.move_pin(&paths[1], 3));
    assert_eq!(shown(&home), ["d", "W-a", "W-c", "W-b"]);
    finish(home.move_pin(&paths[0], 0));
    assert_eq!(shown(&home), ["a", "d", "W-c", "W-b"]);
    finish(home.rename_group("W-", Some("X-".into())));
    // It survives a restart.
    let again = folder.home();
    again.watch_pins().recv_blocking().unwrap();
    assert_eq!(shown(&again), ["a", "d", "X-c", "X-b"]);
    finish(again.rename_group("X-", None));
    finish(again.group_pin(&paths[0], Some("  ".into())));
    assert_eq!(shown(&again), ["d", "c", "b", "a"]);
}

#[test]
fn recent_folders_are_the_newest_ones_that_may_be_shown() {
    let place = TestFolder::new();
    let home = place.home();
    let (old, new, hidden) = (place.file("old/a.txt"), place.file("new/b.txt"), place.file("hidden/c.txt"));
    let folder = |file: &Path| file.parent().unwrap().to_owned();
    let gone = place.0.join("gone").join("d.txt");
    remember(&home, &[opened(&old, 9), opened(&new, 5), opened(&old, 7), opened(&hidden, 1), opened(&gone, 2)]);
    finish(home.never_suggest(Never::Folder(folder(&hidden))));
    let pinned = place.0.join("pinned");
    fs::create_dir(&pinned).unwrap();
    finish(home.pin(&pinned));
    finish(home.pin(&folder(&new)));
    assert_eq!(home.recent_folders(9), [folder(&new), folder(&old), pinned]);
    assert_eq!(home.recent_folders(1), [folder(&new)]);
}
