//! Speed and memory with millions of made-up names. Run with:
//! `cargo test --release -p backend-index -- --ignored --nocapture --test-threads 1 speed`

use std::{
    fs,
    path::Path,
    sync::{Arc, atomic::Ordering, mpsc::channel},
    time::{Duration, Instant},
};

use backend_core::search::Words;
use backend_system::signal::Signal;

use crate::{
    drive::Drive,
    drive::journal::{Position, changed_since, position},
    drive::list::{Entry, FOLDER, list_folder},
    names::search::{Previous, Results, Scope, now, search},
    names::snapshot,
    names::totals::total,
    names::{Names, ROOT},
};

const NAMES: usize = 5_000_000;
const WORDS: [&str; 24] = [
    "Report",
    "invoice",
    "photo",
    "IMG",
    "final",
    "Copy",
    "node",
    "index",
    "module",
    "Setup",
    "readme",
    "data",
    "test",
    "Übersicht",
    "отчёт",
    "music",
    "cache",
    "manifest",
    "icon",
    "backup",
    "summer",
    "Annual",
    "lib",
    "release",
];
const ENDINGS: [&str; 8] = ["txt", "js", "png", "JPG", "dll", "docx", "json", "h"];

/// The same made-up numbers every time.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % limit
    }
}

fn made_up_names() -> Names {
    let mut numbers = Numbers(7);
    let mut names = Names::new();
    let mut folders = vec![ROOT];
    let now = now();
    let mut parent = ROOT;
    for number in 0..NAMES {
        let mut word = || WORDS[numbers.below(WORDS.len())];
        let (first, second) = (word(), word());
        let folder = numbers.below(10) == 0;
        let name = match folder {
            true => format!("{first}-{}", numbers.below(100_000)),
            false => {
                format!("{first}_{second} {}.{}", numbers.below(1_000_000), ENDINGS[numbers.below(ENDINGS.len())])
            }
        };
        // A scan adds the contents of a folder one after the other.
        if number % 10 == 0 {
            parent = folders[numbers.below(folders.len())];
        }
        let flags = if folder { FOLDER } else { 0 };
        let modified = now - numbers.below(100_000_000) as u32;
        let entry = Entry { name: name.into(), size: numbers.below(1 << 30) as u64, modified, flags, file: 0 };
        let id = names.add(parent, &entry).unwrap();
        if folder {
            folders.push(id);
        }
    }
    names
}

fn drive(names: Names) -> Arc<Drive> {
    let drive = Drive::new("R:\\".into(), names, Signal::new().unwrap(), channel().0);
    drive.online.store(true, Ordering::Release);
    Arc::new(drive)
}

#[test]
#[ignore = "needs a release build and a few hundred MB of memory"]
fn speed_of_search_and_snapshot() {
    let eight = rayon::ThreadPoolBuilder::new().num_threads(8).build().unwrap();
    let names = made_up_names();
    println!("{NAMES} names, {} MB of text, {} MB in all", names.block.text.len() >> 20, names.memory() >> 20);

    let file = std::env::temp_dir().join(format!("index-speed-{}.names", std::process::id()));
    let started = Instant::now();
    snapshot::save(&names, None, &file).unwrap();
    println!("save {:?}, {} MB", started.elapsed(), fs::metadata(&file).unwrap().len() >> 20);
    let mut loads: Vec<Duration> = (0..5)
        .map(|_| {
            let started = Instant::now();
            drop(eight.install(|| snapshot::load(&file)).unwrap());
            started.elapsed()
        })
        .collect();
    loads.sort();
    fs::remove_file(&file).unwrap();
    println!("load, middle of 5: {:?}, slowest {:?}", loads[2], loads[4]);

    let drives = [drive(names)];
    let run = |previous: &Previous, typed: &str, scope: &Scope| -> (Duration, Results) {
        let words = Words::parse(typed).unwrap();
        let started = Instant::now();
        let results = eight.install(|| search(&drives, previous, &words, scope, 200, &|| false)).unwrap();
        (started.elapsed(), results)
    };
    let mut slowest = Duration::ZERO;
    let folder = drives[0].names.read().unwrap().path(1, Path::new("R:\\"));
    for (typed, scope) in [
        ("e", Scope::Everywhere),
        ("1", Scope::Everywhere),
        (".", Scope::Everywhere),
        ("re", Scope::Everywhere),
        ("report", Scope::Everywhere),
        ("ОТЧЁТ", Scope::Everywhere),
        ("report final 77", Scope::Everywhere),
        ("e t 1", Scope::Everywhere),
        ("nothing like this", Scope::Everywhere),
        ("e type:photo", Scope::Everywhere),
        ("type:photo", Scope::Everywhere),
        ("changed:week", Scope::Everywhere),
        ("e", Scope::Below("R:\\".into())),
        ("e", Scope::Below(folder)),
    ] {
        let mut times: Vec<Duration> = (0..15).map(|_| run(&Previous::default(), typed, &scope).0).collect();
        times.sort();
        if scope == Scope::Everywhere {
            slowest = slowest.max(times[7]);
        }
        println!("{typed:20} middle {:?}, slowest {:?}", times[7], times[14]);
    }
    let mut slowest_look = Duration::ZERO;
    // These look at every name, so they may take a little longer.
    for typed in ["*.docx", r"regex:_\w+ \d{4}\.", "path:report invoice", "path:report", "reprot", "presentatoin fnial"]
    {
        let words = Words::parse(typed).unwrap();
        let words = words.nearly().unwrap_or(words);
        let mut times: Vec<_> = (0..15)
            .map(|_| {
                let started = Instant::now();
                let found =
                    eight.install(|| search(&drives, &Previous::default(), &words, &Scope::Everywhere, 200, &|| false));
                (started.elapsed(), found.unwrap().total)
            })
            .collect();
        times.sort();
        println!("{typed:20} middle {:?}, slowest {:?}, {} matches", times[7].0, times[14].0, times[7].1);
        slowest_look = slowest_look.max(times[7].0);
    }
    let previous = Previous::default();
    for typed in ["r", "re", "rep", "repo", "report 1", "report 12", "report 123", "report 1234"] {
        let (time, narrowed) = run(&previous, typed, &Scope::Everywhere);
        let (_, full) = run(&Previous::default(), typed, &Scope::Everywhere);
        assert_eq!((narrowed.total, narrowed.found), (full.total, full.found));
        println!("typing {typed:12} {time:?}, {} matches", full.total);
    }
    assert!(slowest <= Duration::from_millis(30), "{slowest:?}");
    assert!(slowest_look <= Duration::from_millis(200), "{slowest_look:?}");
    assert!(loads[2] <= Duration::from_millis(500), "{loads:?}");
}

/// Adding up a whole drive, and one file in a hundred with two names.
#[test]
#[ignore = "needs a release build and a few hundred MB of memory"]
fn speed_of_folder_sizes() {
    let mut names = made_up_names();
    let ids: Vec<u32> = (1..NAMES as u32).filter(|id| !names.is_folder(*id)).step_by(100).collect();
    names.set_links(ids.iter().enumerate().map(|(at, id)| (at as u64 / 2, *id)).collect());
    // A table keeps an eighth free, and one more byte for each place.
    let places = (names.links.capacity() * 8 / 7).next_power_of_two();
    let more = places * (size_of::<(u32, u64)>() + 1);
    println!("{} names of shared files take {} KB, or {} bytes each", ids.len(), more >> 10, more / ids.len());
    let mut times: Vec<Duration> = (0..9)
        .map(|_| {
            let started = Instant::now();
            assert!(total(&names, ROOT, false, &|| false).unwrap().bytes > 0);
            started.elapsed()
        })
        .collect();
    times.sort();
    println!("whole drive, middle {:?}, slowest {:?}", times[4], times[8]);
    assert!(times[4] <= Duration::from_secs(1), "{times:?}");
}

/// Set INDEX_SCAN_ROOTS to drives with `;` between them. Only totals are printed.
#[test]
#[ignore = "reads whole drives"]
fn scan_of_real_drives() {
    let Ok(roots) = std::env::var("INDEX_SCAN_ROOTS") else { return };
    let folder = std::env::temp_dir().join(format!("index-scan-{}", std::process::id()));
    let index = crate::Index::new(&folder);
    let started = Instant::now();
    for root in roots.split(';') {
        index.add_drive(Path::new(root)).unwrap();
    }
    let finished = |drive: &crate::DriveStatus| drive.names > 0 && !drive.scanning;
    let words = Words::parse("e").unwrap();
    let mut first = None;
    while !index.status().iter().all(finished) {
        std::thread::sleep(Duration::from_millis(20));
        // Searching all the time would slow the scan that is measured.
        if first.is_none() && !index.search(&words, &Scope::Everywhere, 10, &|| false).unwrap().found.is_empty() {
            first = Some(started.elapsed());
        }
    }
    println!("scan {:?}, first results after {first:?}", started.elapsed());
    for (number, drive) in index.status().iter().enumerate() {
        println!("drive {number}: {} names, {} skipped", drive.names, drive.skipped);
    }
    drop(index);
    fs::remove_dir_all(&folder).unwrap();
}

/// How long the next start takes after the app was closed for a while. Set INDEX_SCAN_ROOTS as above.
#[test]
#[ignore = "reads what changed on whole drives"]
fn speed_of_catching_up_on_real_drives() {
    let Ok(roots) = std::env::var("INDEX_SCAN_ROOTS") else { return };
    for root in roots.split(';').map(Path::new) {
        let now = position(root).unwrap();
        for megabytes in [1, 4, 16, 28] {
            let since = Position { next: (now.next - (megabytes << 20)) & !4095, ..now };
            let started = Instant::now();
            let folders = changed_since(root, since, &|| false).map(|(folders, _)| folders);
            let found = started.elapsed();
            for folder in folders.iter().flat_map(|folders| folders.keys()) {
                let _ = list_folder(&root.join(folder));
            }
            let count = folders.map(|folders| folders.len());
            println!(
                "{megabytes} MB of the list: {count:?} folders, found {found:?}, all read {:?}",
                started.elapsed()
            );
        }
    }
}
