//! The real program, asked in the way the app does it. Everything happens in folders of the tests.

#![allow(clippy::unwrap_used, clippy::panic)]

mod samples;

use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use backend_core::search::{Build, BuildDone, BuildPart, Find, Hit, TextAsk, TextDone, TextPart, Touched, WaitsFor};
use plugin_api::{Plugin, PluginError};

/// Threads that read for the index wait while other programs need the processor, such as a compiler.
const LIMIT: Duration = Duration::from_secs(60);

struct Test {
    folder: PathBuf,
    plugin: Plugin,
}

impl Test {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("text-index-{name}-{}", std::process::id()));
        fs::create_dir_all(folder.join("files")).unwrap();
        fs::create_dir_all(folder.join("data")).unwrap();
        let program = env!("CARGO_BIN_EXE_undofold-text-index").into();
        let plugin = Plugin::at(program, vec![folder.join("data").into()]);
        Self { folder, plugin }
    }

    fn files(&self) -> PathBuf {
        self.folder.join("files")
    }

    fn write(&self, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
        let path = self.files().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    fn ask(&self, find: Find) -> Result<(Vec<Hit>, TextDone), PluginError> {
        let mut hits = Vec::new();
        let done = self.plugin.call(&TextAsk::Find(find), LIMIT, &|| false, &mut |part| {
            if let TextPart::Hits(new) = part {
                hits.extend(new);
            }
        })?;
        hits.sort_by(|one: &Hit, other| one.path.cmp(&other.path));
        Ok((hits, done))
    }

    /// Reads the files themselves.
    fn find(&self, typed: &str) -> Vec<(String, Option<u32>, String)> {
        self.short(self.ask(self.direct(typed)).unwrap().0)
    }

    /// Asks the index and nothing else.
    fn find_indexed(&self, typed: &str) -> Vec<(String, Option<u32>, String)> {
        let known = vec![self.files()];
        self.short(self.ask(Find { index: true, known, ..self.direct(typed) }).unwrap().0)
    }

    fn direct(&self, typed: &str) -> Find {
        let places = vec![self.files()];
        Find {
            typed: typed.into(),
            clock: 0,
            places,
            below: true,
            index: false,
            known: Vec::new(),
            changed: Vec::new(),
        }
    }

    fn short(&self, hits: Vec<Hit>) -> Vec<(String, Option<u32>, String)> {
        let name = |path: &Path| path.strip_prefix(self.files()).unwrap().to_str().unwrap().replace('\\', "/");
        hits.into_iter().map(|hit| (name(&hit.path), hit.line.number, hit.line.text)).collect()
    }

    /// Goes on when other tests keep the PC busy. On battery there is nothing to test.
    fn build(&self, changed: Option<Vec<Touched>>) -> Option<u64> {
        for _ in 0..60 {
            let build = Build { folders: vec![self.files()], changed: changed.clone() };
            let done: BuildDone =
                self.plugin.call(&TextAsk::Build(build), LIMIT, &|| false, &mut |_: BuildPart| ()).unwrap();
            match done.waits_for {
                None => return Some(done.files),
                Some(WaitsFor::Power) => return None,
                Some(WaitsFor::Quiet) => println!("others need the processor, {} files so far", done.files),
            }
        }
        panic!("the PC never calmed down");
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        // The program ends with its `Plugin`, and until then its files cannot go.
        self.plugin = Plugin::at(PathBuf::new(), Vec::new());
        for _ in 0..100 {
            if fs::remove_dir_all(&self.folder).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn hit(name: &str, line: u32, text: &str) -> (String, Option<u32>, String) {
    (name.into(), Some(line), text.into())
}

#[test]
fn text_is_found_with_its_line_and_filters_narrow_it() {
    let test = Test::new("direct");
    test.write("a.txt", "one\ntwo Budgets\n");
    test.write("deep/er/b.md", "budget");
    test.write("c.txt", "nothing");
    test.write("picture.png", samples::noise(100_000));
    let (hits, done) = test.ask(test.direct("text:budget")).unwrap();
    assert_eq!(hits[0].line.marks, [(4, 10)]);
    assert_eq!(test.short(hits), [hit("a.txt", 2, "two Budgets"), hit("deep/er/b.md", 1, "budget")]);
    assert_eq!((done.looked.read, done.looked.skipped, done.is_cut), (3, 1, false));

    assert_eq!(test.find("type:md text:budget"), [hit("deep/er/b.md", 1, "budget")]);
    assert_eq!(test.find("a text:budget"), [hit("a.txt", 2, "two Budgets")]);
    assert_eq!(test.find(r"pattern:t\w+ b"), [hit("a.txt", 2, "two Budgets")]);
    assert_eq!(test.find("path:deep *.md date:today text:budget"), [hit("deep/er/b.md", 1, "budget")]);
    assert_eq!(test.find("ext:txt regex:^. text:budget"), [hit("a.txt", 2, "two Budgets")]);
    assert_eq!(test.find("path:other text:budget"), []);
    let only_here = Find { below: false, ..test.direct("text:budget") };
    assert_eq!(test.short(test.ask(only_here).unwrap().0), [hit("a.txt", 2, "two Budgets")]);
    // Two places that overlap give each file once.
    let twice = Find { places: vec![test.files().join("deep"), test.files()], ..test.direct("text:budget") };
    assert_eq!(test.ask(twice).unwrap().0.len(), 2);
}

#[test]
fn what_makes_no_sense_is_refused() {
    let test = Test::new("refused");
    let code = |find| test.ask(find).err();
    assert_eq!(code(test.direct("pattern:(")), Some(PluginError::Failed("bad_pattern".into())));
    assert_eq!(code(test.direct("only a name")), Some(PluginError::Failed("nothing_to_find".into())));
    let gone = Find { places: vec![test.files().join("gone")], ..test.direct("text:a") };
    assert_eq!(code(gone), Some(PluginError::Failed("missing".into())));
    assert_eq!(test.find("text:a"), [], "and it still works");
}

#[test]
fn it_stops_at_once_and_ends_when_there_is_too_much() {
    let test = Test::new("stop");
    for number in 0..1500 {
        test.write(&format!("{}/{number}.txt", number % 20), "the same word");
    }
    let (hits, done) = test.ask(test.direct("text:same")).unwrap();
    assert!(done.is_cut && hits.len() >= 1000 && hits.len() < 1500);

    let stopped = Cell::new(None::<Instant>);
    let mut first = |_: TextPart| stopped.set(stopped.get().or(Some(Instant::now())));
    let answer: Result<TextDone, _> =
        test.plugin.call(&TextAsk::Find(test.direct("text:same")), LIMIT, &|| stopped.get().is_some(), &mut first);
    assert_eq!(answer.err(), Some(PluginError::Stopped));
    assert!(stopped.get().unwrap().elapsed() < Duration::from_millis(500));
}

/// Whether Windows can read the text of files with this ending.
fn has_filter(ending: &str) -> bool {
    let key = format!(r"HKCR\{ending}\PersistentHandler");
    std::process::Command::new("reg").args(["query", &key]).output().unwrap().status.success()
}

#[test]
fn documents_are_read_by_the_filters_of_windows_and_a_damaged_one_is_passed_over() {
    let test = Test::new("documents");
    test.write("letter.docx", samples::docx(&["Dear reader", "the zebra budget"]));
    test.write("paper.pdf", samples::pdf("A zebra on paper"));
    test.write("broken.docx", samples::noise(5000));
    test.write("broken.pdf", b"%PDF-1.4 zebra");
    test.write("empty.docx", b"");
    test.write("plain.txt", "zebra");
    let found = test.find("text:zebra");
    let names: Vec<&str> = found.iter().map(|(name, ..)| name.as_str()).collect();
    // Not every Windows has the filters: a server has none for Word, and some have none for PDF.
    let expected = [("letter.docx", ".docx"), ("paper.pdf", ".pdf"), ("plain.txt", ".txt")];
    let expected = expected.iter().filter(|(_, ending)| *ending == ".txt" || has_filter(ending)).map(|(name, _)| *name);
    assert_eq!(names, expected.collect::<Vec<_>>());
    if let Some((_, line, text)) = found.iter().find(|(name, ..)| name == "letter.docx") {
        assert!(line.is_none() && text.contains("the zebra budget"));
    }

    if test.build(None).is_some() {
        assert_eq!(test.find_indexed("text:zebra"), found, "the index kept the text of documents");
    }
}

/// `attrib` marks the files as if their content was not on this PC. Opening them would really work.
#[test]
fn a_file_that_is_only_in_the_cloud_is_never_opened() {
    let test = Test::new("cloud");
    let files = [
        test.write("away.txt", "zebra"),
        test.write("away.docx", samples::docx(&["zebra"])),
        test.write("away.mp3", samples::mp3("zebra", "someone")),
    ];
    for file in &files {
        assert!(std::process::Command::new("attrib").arg("+O").arg(file).status().unwrap().success());
    }
    test.write("here.txt", "zebra");
    let (hits, done) = test.ask(test.direct("text:zebra")).unwrap();
    assert_eq!(test.short(hits), [hit("here.txt", 1, "zebra")]);
    assert_eq!((done.looked.read, done.looked.skipped), (1, 3));
    assert_eq!(test.find("title:zebra"), []);
    // On a busy PC the index rightly waits, and there is nothing to ask it.
    if test.build(None).is_none() {
        return;
    }
    assert_eq!(test.find_indexed("text:zebra"), [hit("here.txt", 1, "zebra")]);
    // The way of a change that was just heard of asks nobody else.
    let changed = files.map(|path| Touched { path, moved: false }).into();
    let ask = Find { index: true, known: vec![test.files()], changed, ..test.direct("text:zebra") };
    assert_eq!(test.ask(ask).unwrap().0.len(), 1);
}

#[test]
fn details_of_music_and_photos_are_searched() {
    let test = Test::new("details");
    test.write("one.mp3", samples::mp3("Waterloo", "Björn & Benny"));
    test.write("two.mp3", samples::mp3("Other", "Someone"));
    test.write("three.jpg", samples::photo("Kamera X100", "2024:05:31 10:20:30"));
    test.write("notes.txt", "Waterloo");
    let names = |typed| test.find(typed).into_iter().map(|(name, _, text)| (name, text)).collect::<Vec<_>>();
    assert_eq!(names("title:water"), [("one.mp3".into(), "Waterloo".into())]);
    assert_eq!(names("artist:\"björn & BENNY\" title:loo"), [("one.mp3".into(), "Björn & Benny, Waterloo".into())]);
    assert_eq!(names("camera:x100"), [("three.jpg".into(), "Kamera X100".into())]);
    assert_eq!(names("taken:2024-05"), [("three.jpg".into(), "2024-05-31".into())]);
    assert_eq!(names("taken:2023"), []);
}

#[test]
fn the_index_gives_the_same_answers_and_follows_changes() {
    let test = Test::new("index");
    let first = test.write("a.txt", "Größe des Haushalts\n報告書を読む\n");
    test.write("deep/b.txt", "haushalt");
    test.write("deep/c.png", samples::noise(10_000));
    test.write("large.log", format!("{}haushalt", "filling line\n".repeat(400_000)));
    let Some(files) = test.build(None) else { return };
    assert_eq!(files, 3, "one has no text");
    for typed in [
        "text:haushalt",
        "text:GRÖSSE",
        "text:報告書",
        "text:aushal größe",
        "text:nope",
        "b text:haushalt",
        "text:読む",
        r"pattern:\bh",
    ] {
        assert_eq!(test.find_indexed(typed), test.find(typed), "{typed}");
    }
    assert_eq!(test.find_indexed("text:haushalt").len(), 3, "the large one is read itself");

    let touched = |path: PathBuf, moved| Touched { path, moved };
    // Changed, but the index was not told yet.
    fs::write(&first, "Zebra").unwrap();
    assert_eq!(test.find_indexed("text:größe"), [], "an old answer is never shown");
    let changed = Find {
        index: true,
        known: vec![test.files()],
        changed: vec![touched(first.clone(), false)],
        ..test.direct("text:zebra")
    };
    assert_eq!(test.short(test.ask(changed).unwrap().0), [hit("a.txt", 1, "Zebra")]);
    test.build(Some(vec![touched(first.clone(), false)]));
    assert_eq!(test.find_indexed("text:zebra"), [hit("a.txt", 1, "Zebra")]);

    // A folder with a new name, and one file that is gone.
    fs::rename(test.files().join("deep"), test.files().join("other")).unwrap();
    fs::remove_file(&first).unwrap();
    let moved = vec![touched(test.files().join("other"), true), touched(test.files().join("other/b.txt"), false)];
    let not_yet = Find { index: true, known: vec![test.files()], changed: moved, ..test.direct("text:haushalt") };
    assert_eq!(test.short(test.ask(not_yet).unwrap().0).len(), 2, "a folder with a new name is looked through itself");
    let news =
        vec![touched(test.files().join("deep"), true), touched(test.files().join("other"), true), touched(first, true)];
    assert_eq!(test.build(Some(news)), Some(2));
    assert_eq!(
        test.find_indexed("text:haushalt"),
        [hit("large.log", 400_001, "haushalt"), hit("other/b.txt", 1, "haushalt")]
    );

    // Without being told, comparing everything finds it too.
    test.write("new.txt", "haushalt");
    fs::remove_dir_all(test.files().join("other")).unwrap();
    assert_eq!(test.build(None), Some(2));
}

#[test]
fn a_damaged_index_is_made_anew_and_other_folders_leave_it() {
    let test = Test::new("damaged");
    test.write("a.txt", "haushalt");
    let index = test.folder.join("data/text-index/words.db");
    fs::create_dir_all(index.parent().unwrap()).unwrap();
    fs::write(&index, samples::noise(20_000)).unwrap();
    assert_eq!(test.find_indexed("text:haushalt").len(), 1, "read directly instead");
    if test.build(None).is_none() {
        return;
    }
    assert_eq!(test.find_indexed("text:haushalt"), [hit("a.txt", 1, "haushalt")]);
    let nothing = Build { folders: Vec::new(), changed: None };
    let done: BuildDone = test.plugin.call(&TextAsk::Build(nothing), LIMIT, &|| false, &mut |_: BuildPart| ()).unwrap();
    assert!(done.files == 0 || done.waits_for.is_some());
}

/// Run with `cargo test --release -p plugin-text-index --test program -- --ignored --nocapture`.
#[test]
#[ignore = "makes 20,000 files and only measures"]
fn speed_with_many_files() {
    let test = Test::new("speed");
    let syllables =
        ["ba", "ker", "lo", "min", "ta", "re", "sul", "vi", "on", "da", "pre", "gu", "sto", "ne", "fi", "qua"];
    let mut seed = 1_u64;
    let mut next = |below: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % below
    };
    let mut bytes = 0;
    for number in 0..20_000 {
        let mut text = String::new();
        for at in 0..next(1000) + 20 {
            (0..next(3) + 1).for_each(|_| text += syllables[next(16) as usize]);
            text.push(if at % 11 == 10 { '\n' } else { ' ' });
        }
        if number % 4000 == 7 {
            text += "\nthe hidden Wombat";
        }
        bytes += text.len();
        test.write(&format!("{}/{}/{number}.txt", number % 20, number % 317), text);
    }
    println!("20,000 files, {} MB", bytes >> 20);
    let measure = |name: &str, find: &dyn Fn() -> Find| {
        let mut times: Vec<_> = (0..7)
            .map(|_| {
                let started = Instant::now();
                let mut first = None;
                let mut count = 0;
                let done: TextDone = test
                    .plugin
                    .call(&TextAsk::Find(find()), LIMIT, &|| false, &mut |part| {
                        if let TextPart::Hits(hits) = part {
                            first.get_or_insert_with(|| started.elapsed());
                            count += hits.len();
                        }
                    })
                    .unwrap();
                (started.elapsed(), first, count, done.looked.read)
            })
            .collect();
        times.sort();
        println!("{name:34} middle {:?}, slowest {:?}", times[3], times[6].0);
    };
    let test = &test;
    let direct = |typed: &'static str| move || test.direct(typed);
    for typed in ["text:wombat", "text:hidden wombat", "text:baker", r"pattern:w\w+bat", "text:nowhere"] {
        measure(&format!("direct {typed}"), &direct(typed));
    }
    let started = Instant::now();
    if test.build(None).is_none() {
        return;
    }
    let size = |name: &str| fs::metadata(test.folder.join("data/text-index").join(name)).map_or(0, |data| data.len());
    println!(
        "built in {:?}, {} MB and {} MB of log",
        started.elapsed(),
        size("words.db") >> 20,
        size("words.db-wal") >> 20
    );
    let started = Instant::now();
    test.build(None);
    println!("compared in {:?}", started.elapsed());
    for typed in ["text:wombat", "text:hidden wombat", "text:baker", "text:nowhere", "text:sulviondapre"] {
        let known = || Find { index: true, known: vec![test.files()], ..test.direct(typed) };
        measure(&format!("index {typed}"), &known);
    }
}
