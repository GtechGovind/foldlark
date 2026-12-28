use super::*;
use crate::search::LIMIT;
use crate::{Engine, Shared, git::Git, search::Search, settings::SettingsStore, text_index::TextIndexState};
use std::{fs, path::Path, thread, time::Instant};

/// Holds "files" with three texts, and "data" for the engine.
struct Test {
    folder: PathBuf,
    settings: SettingsStore,
    search: Option<Search>,
}

impl Test {
    /// `None` when the plugin was not built, which only happens when this package is tested alone.
    fn new(name: &str) -> Option<Self> {
        let own = std::env::current_exe().unwrap();
        let program = own.ancestors().map(|folder| folder.join("foldlark-text-index.exe")).find(|path| path.exists());
        let Some(program) = program else {
            println!("skipped, because plugins/text-index is not built");
            return None;
        };
        let folder = std::env::temp_dir().join(format!("engine-inside-{name}-{}", std::process::id()));
        fs::create_dir_all(folder.join("files/deep")).unwrap();
        fs::create_dir_all(folder.join("data")).unwrap();
        for (file, text) in [("a.txt", "one\nthe budget"), ("deep/b.txt", "Budget 2024"), ("c.txt", "nothing")] {
            fs::write(folder.join("files").join(file), text).unwrap();
        }
        let shared = Shared::new(&folder.join("data"));
        let plugin = Plugin::at(program, vec![folder.join("data").into()]);
        let search = Some(Search::with_plugin(&shared, Git::new(&shared.data), plugin));
        Some(Self { folder, settings: SettingsStore::new(&shared), search })
    }

    fn search(&self) -> &Search {
        self.search.as_ref().unwrap()
    }

    fn files(&self) -> PathBuf {
        self.folder.join("files")
    }

    fn last(&self, typed: &str, scope: Scope) -> Result<Answer, &'static str> {
        last(self.search(), typed, scope)
    }

    fn names(&self, typed: &str) -> Vec<String> {
        let answer = self.last(typed, Scope::Below(self.files())).unwrap();
        let mut names: Vec<String> = answer.found.into_iter().map(|found| found.item.name).collect();
        names.sort();
        names
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        self.search().close();
        // Ends the plugin, whose log is open until then.
        self.search = None;
        for _ in 0..100 {
            if fs::remove_dir_all(&self.folder).is_ok() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

fn last(search: &Search, typed: &str, scope: Scope) -> Result<Answer, &'static str> {
    let running = search.files(Words::parse(typed).unwrap(), scope).unwrap();
    std::iter::from_fn(|| running.next_blocking()).last().unwrap()
}

#[test]
fn text_inside_files_is_found_with_its_line() {
    let Some(test) = Test::new("find") else { return };
    let answer = test.last("text:budget", Scope::Below(test.files())).unwrap();
    assert_eq!((answer.total, answer.state), (2, State::Complete));
    let inside = answer.inside.unwrap();
    let line = &inside.lines[&test.files().join("a.txt")];
    assert_eq!((line.number, line.text.as_str(), line.marks.as_slice()), (Some(2), "the budget", &[(4, 10)][..]));
    assert_eq!((inside.looked, inside.is_cut), (Looked { read: 3, skipped: 0 }, false));
    let here = test.last("text:budget", Scope::Folder(test.files())).unwrap();
    assert_eq!(here.total, 1);

    assert_eq!(test.last("pattern:(", Scope::Below(test.files())).err(), Some("bad_pattern"));
    assert_eq!(test.last("text:a", Scope::Below(test.files().join("gone"))).err(), Some("missing"));
    let nothing = test.last("text:", Scope::Below(test.files())).unwrap();
    assert_eq!((nothing.total, nothing.state), (0, State::Complete));
}

#[test]
fn without_the_program_only_this_search_fails() {
    let folder = std::env::temp_dir().join(format!("engine-inside-missing-{}", std::process::id()));
    fs::create_dir_all(folder.join("files")).unwrap();
    fs::write(folder.join("files/budget.txt"), "budget").unwrap();
    let engine = Engine::new(&folder.join("data"));
    let scope = || Scope::Below(folder.join("files"));
    assert_eq!(last(&engine.search, "text:budget", scope()).err(), Some("plugin_missing"));
    assert_eq!(last(&engine.search, "budget", scope()).unwrap().total, 1);
    drop(engine);
    let _ = fs::remove_dir_all(folder);
}

#[test]
fn the_index_reads_the_chosen_folder_follows_it_and_is_deleted() {
    let Some(test) = Test::new("index") else { return };
    let search = test.search();
    search.start(&test.settings);
    assert_eq!(search.text_index_info().state, TextIndexState::Off, "off until the user turns it on");
    let chosen = test.files().join("deep").display().to_string();
    let change = |on: bool, folders: Vec<String>| {
        test.settings.change(|now| (now.index, now.text_index, now.text_index_folders) = (false, on, folders)).unwrap();
        search.follow(&test.settings);
    };
    change(true, vec![chosen.clone()]);
    assert_eq!(search.text_index_info().state, TextIndexState::Starting);
    // Changes that wait for the next round must be found too, so the state does not matter from here on.
    let started = Instant::now();
    let is_ready = || {
        let state = search.text_index_info().state;
        // On battery and on a busy PC it rightly waits.
        matches!(state, TextIndexState::Ready) || started.elapsed() > Duration::from_secs(60)
    };
    while !is_ready() {
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(test.names("text:budget"), ["a.txt", "b.txt"], "one from the index and one read directly");
    if search.text_index_info().state == TextIndexState::Ready {
        assert_eq!(search.text_index_info().files, 1, "only the chosen folder is in it");
        fs::write(test.files().join("deep/new.txt"), "a budget").unwrap();
        fs::write(test.files().join("deep/b.txt"), "changed").unwrap();
        let started = Instant::now();
        while test.names("text:budget") != ["a.txt", "new.txt"] {
            assert!(started.elapsed() < Duration::from_secs(5), "changes are found before they are in the index");
            thread::sleep(Duration::from_millis(50));
        }
    }
    let folder = test.folder.join("data/text-index");
    assert!(search.text_index_info().disk > 0);
    search.forget_text();
    assert_eq!(search.text_index_info().state, TextIndexState::Off, "one step turns it off and deletes it");
    change(false, vec![chosen]);
    let started = Instant::now();
    while folder.exists() || search.text_index_info().disk > 0 {
        assert!(started.elapsed() < Duration::from_secs(10), "it is deleted");
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(test.names("text:budget").len(), 2, "and everything is still found");
}

fn hit(path: &str, text: &str, marks: &[(usize, usize)]) -> Hit {
    let line = MatchLine { number: Some(1), text: text.into(), marks: marks.into() };
    Hit { path: path.into(), size: 1, modified: 1, hidden: false, system: false, rank: 0, line }
}

#[test]
fn odd_answers_are_left_out() {
    let is_fine = |path, text, marks: &[_]| checked(hit(path, text, marks)).is_some();
    assert!(is_fine(r"C:\a\b.txt", "größe", &[(0, 2), (2, 4)]));
    for path in ["b.txt", r"C:\a\..\b.txt", r"C:\", ""] {
        assert!(!is_fine(path, "a", &[]), "{path}");
    }
    for marks in [&[(0, 9)][..], &[(3, 4)], &[(2, 1)], &[(2, 4), (0, 1)], &[(1, 1)], &[(0, usize::MAX)]] {
        assert!(!is_fine(r"C:\b.txt", "größe", marks), "{marks:?}");
    }
    assert!(!is_fine(r"C:\b.txt", "two\nlines", &[]) && !is_fine(r"C:\b.txt", &"x".repeat(10_000), &[]));
}

#[test]
fn only_the_best_are_kept_and_the_others_are_counted() {
    let inside = Some(InsideFiles::default());
    let mut answer = Answer { found: Vec::new(), total: 0, state: State::ReadingFiles, inside };
    for number in 0..300_u64 {
        let (mut found, line) = checked(hit(&format!(r"C:\{number}.txt"), "a", &[])).unwrap();
        found.rank = number;
        answer.add([(found.clone(), line.clone()), (found, line)].into_iter(), LIMIT);
    }
    assert_eq!((answer.total, answer.found.len(), answer.inside.unwrap().lines.len()), (300, LIMIT, LIMIT));
    assert_eq!(answer.found[0].path, Path::new(r"C:\299.txt"));
}
