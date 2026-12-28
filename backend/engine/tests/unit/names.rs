use std::{fs, sync::Arc, thread};

use backend_core::organise::{List, ListId, TagLook};

use super::*;
use crate::{
    Engine,
    private::PrivateFolder,
    search::{Answer, State},
};

/// A folder of its own with a disk to search and the app's data beside it.
struct Test {
    root: PathBuf,
    engine: Engine,
}

const NAMES: [&str; 6] =
    ["report.txt", "report 2024.pdf", "inner/old report.txt", "inner/repotr plan.txt", "inner/other.pdf", "notes.txt"];

impl Test {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("engine-names-{name}-{}", std::process::id()));
        fs::create_dir_all(root.join("disk/inner")).unwrap();
        for name in NAMES {
            fs::write(root.join("disk").join(name), "budget").unwrap();
        }
        Self { engine: Engine::new(&root.join("data")), root }
    }

    fn disk(&self) -> PathBuf {
        self.root.join("disk")
    }

    fn with_index(self) -> Self {
        let session =
            Session::new(&self.root.join("data/index"), Vec::new(), Arc::new(find_drives), Arc::default()).unwrap();
        let session = self.engine.search.index().use_for_test(session);
        session.index.add_drive(&self.disk()).unwrap();
        let is_read = || session.index.status().iter().all(|drive| drive.online && !drive.scanning);
        for _ in 0..1000 {
            if is_read() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(is_read());
        self
    }

    fn tag(&self, name: &str, items: &[&str]) {
        let list =
            List { id: ListId::NEW, kind: ListKind::Tag, name: name.into(), look: TagLook::default(), search: None };
        let items = items.iter().map(|item| self.disk().join(item)).collect();
        self.engine.organise.save_list(list, items).unwrap().next_blocking().unwrap().unwrap();
    }

    fn ask(&self, typed: &str, scope: Scope) -> Result<Answer, &'static str> {
        let running = self.engine.search.files(Words::parse(typed).unwrap(), scope).unwrap();
        std::iter::from_fn(|| running.next_blocking()).last().unwrap()
    }

    /// The names below the disk, best first.
    fn find(&self, typed: &str) -> Vec<String> {
        let answer = self.ask(typed, Scope::Below(self.disk())).unwrap();
        assert_eq!((answer.state, answer.total), (State::Complete, answer.found.len()));
        answer.found.into_iter().map(|found| found.item.name).collect()
    }

    fn sorted(&self, typed: &str) -> Vec<String> {
        let mut found = self.find(typed);
        found.sort_unstable();
        found
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        self.engine = Engine::new(Path::new(""));
        for _ in 0..300 {
            if fs::remove_dir_all(&self.root).is_ok() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

fn everything_typed_works(test: &Test) {
    assert_eq!(test.sorted("report ext:pdf"), ["report 2024.pdf"]);
    assert_eq!(test.sorted("*.pdf"), ["other.pdf", "report 2024.pdf"]);
    assert_eq!(test.sorted(r"regex:\d{4}"), ["report 2024.pdf"]);
    assert_eq!(test.sorted("path:inner kind:file"), ["old report.txt", "other.pdf", "repotr plan.txt"]);
    assert_eq!(test.sorted("*.txt path:inner report size:<1kb date:today"), ["old report.txt", "repotr plan.txt"]);
    assert!(test.find("report size:>1kb").is_empty() && test.find("report date:<2001").is_empty());
    assert!(test.find("size:lots").is_empty() && test.find("regex:(a").is_empty(), "a mistake alone finds nothing");
    // As typed first, and only then what is close to it.
    let found = test.find("report");
    assert_eq!((found[0].as_str(), found.len()), ("report.txt", 4));
    assert_eq!(found[3], "repotr plan.txt");
    assert_eq!(test.find("ohter"), ["other.pdf"]);
}

#[test]
fn everything_that_can_be_typed_works_without_the_index() {
    let test = Test::new("live");
    everything_typed_works(&test);
    let answer = test.ask("path:inner *.txt", Scope::Folder(test.disk())).unwrap();
    assert!(answer.found.is_empty(), "nothing from below");
    assert_eq!(test.ask("reprot", Scope::Folder(test.disk())).unwrap().found.len(), 2);
}

#[test]
fn everything_that_can_be_typed_works_with_the_index() {
    everything_typed_works(&Test::new("index").with_index());
}

#[test]
fn close_names_are_left_out_when_there_are_enough() {
    let test = Test::new("enough");
    (0..FEW).for_each(|number| fs::write(test.disk().join(format!("report {number}.txt")), "").unwrap());
    assert!(!test.find("report").contains(&"repotr plan.txt".to_owned()));
}

#[test]
fn a_tag_goes_together_with_everything_else() {
    let test = Test::new("tags");
    test.tag("Tax 2024", &["report.txt", "report 2024.pdf", "inner/other.pdf"]);
    test.tag("urgent", &["report 2024.pdf", "inner"]);
    assert_eq!(test.sorted("tag:urgent"), ["inner", "report 2024.pdf"]);
    assert_eq!(test.sorted(r#"tag:"tax 2024" ext:pdf"#), ["other.pdf", "report 2024.pdf"]);
    assert_eq!(test.find(r#"tag:"tax 2024" tag:urgent"#), ["report 2024.pdf"]);
    assert_eq!(test.find(r#"tag:"Tax 2024" path:inner"#), ["other.pdf"]);
    assert_eq!(test.find(r#"tag:"Tax 2024" reprot ext:txt"#), ["report.txt"]);
    let here = test.ask(r#"tag:"tax 2024""#, Scope::Folder(test.disk().join("inner"))).unwrap();
    assert_eq!(here.found.len(), 1);
    // One that is gone leaves the results, and a tag that does not exist is explained.
    fs::remove_file(test.disk().join("report.txt")).unwrap();
    assert!(test.find(r#"tag:"tax 2024" ext:txt"#).is_empty());
    let words = Words::parse("tag:urgent tag:nothing").unwrap();
    assert_eq!(test.engine.organise.unknown_tag(&words), Some("nothing"));
    assert!(test.find("tag:nothing").is_empty());
}

#[test]
fn a_tag_works_in_a_private_window_and_nothing_else_stays() {
    let test = Test::new("private");
    test.tag("urgent", &["report.txt"]);
    let folder = PrivateFolder::new(&test.root).unwrap();
    let private = Engine::private(&test.root.join("data"), &folder).unwrap();
    let running = private.search.files(Words::parse("tag:urgent").unwrap(), Scope::Everywhere).unwrap();
    let answer = std::iter::from_fn(|| running.next_blocking()).last().unwrap().unwrap();
    assert_eq!(answer.found.len(), 1);
}

#[test]
fn a_pattern_that_takes_too_long_is_stopped() {
    let test = Test::new("slow").with_index();
    let running = crate::Running::start("slow", move |events, cancel| {
        let scope = Scope::Below(test.disk());
        let session = test.engine.search.index_for(&scope).unwrap();
        let ask = |typed: &str| {
            let mut unignored = test.engine.search.unignored(cancel);
            let words = Words::parse(typed).unwrap();
            let found = in_index_for(Duration::ZERO, &session, &words, &scope, 10, &mut unignored, cancel);
            found.map(|found| found.unwrap().total)
        };
        events.send((ask(r"regex:(\w+\s?)+$"), ask("other")));
    });
    assert_eq!(running.unwrap().next_blocking(), Some((Err("too_slow"), Ok(1))));
}
