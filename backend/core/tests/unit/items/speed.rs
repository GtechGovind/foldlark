//! The speed limits of the stories. The numbers count only for a release build:
//! `cargo test --release -p backend-core speed -- --nocapture --test-threads=1`

use super::{names::tests::file, *};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Names like those of a real mixed folder, the same on every run and in no order.
fn mixed_items(count: u64) -> Vec<Item> {
    let endings = ["jpg", "PNG", "txt", "docx", "rs", "pdf", "mp4", "zip"];
    let mut random = 1_u64;
    let mut next = || {
        random = random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        random >> 33
    };
    let mut item = |_| {
        let number = next();
        let ending = endings[(next() % 8) as usize];
        let name = match next() % 4 {
            0 => format!("IMG_2024{:04}_{number:06}.{ending}", next() % 1231),
            1 => format!("Report {} final.{ending}", number % 50_000),
            2 => format!("été à Zürich {number}.{ending}"),
            _ => format!("{number:x}-module.{ending}"),
        };
        Item { size: number, modified: Some(UNIX_EPOCH + Duration::from_secs(next())), ..file(&name) }
    };
    (0..count).map(&mut item).collect()
}

/// Checks the best of several runs, because other programs may slow one down.
fn check(name: &str, limit: Duration, mut work: impl FnMut()) {
    let run = |_| {
        let start = Instant::now();
        work();
        start.elapsed()
    };
    let runs = if cfg!(debug_assertions) { 1 } else { 7 };
    let best = (0..runs).map(run).min().unwrap();
    println!("{name}: {best:?}, limit {limit:?}");
    assert!(cfg!(debug_assertions) || best < limit, "{name} took {best:?}");
}

#[test]
fn a_folder_of_100_000_items_sorts_and_filters_in_time() {
    let items = mixed_items(100_000);
    for by in [SortBy::Name, SortBy::Date, SortBy::Type, SortBy::Size] {
        check(&format!("sort by {by:?}"), Duration::from_millis(100), || {
            sort_items(&items, SortOrder { by, ..SortOrder::default() }, &|| false).unwrap();
        });
    }
    let second =
        SortOrder { by: SortBy::Type, then: Some(Column { by: SortBy::Size, descending: true }), ..Default::default() };
    check("sort by type and size", Duration::from_millis(150), || {
        sort_items(&items, second, &|| false).unwrap();
    });
    let sorted = sort_items(&items, SortOrder::default(), &|| false).unwrap();
    let today = Today::new(UNIX_EPOCH + Duration::from_secs(1_800_000_000), 0);
    for by in [SortBy::Name, SortBy::Date, SortBy::Type, SortBy::Size] {
        check(&format!("group by {by:?}"), Duration::from_millis(100), || {
            let mut rows = sorted.clone();
            let ranks = group_items(&items, &mut rows, by, SortOrder::default(), today);
            assert!(groups(&items, &rows, by, &ranks, today).len() > 1);
        });
    }
    for text in
        ["", "e", "report", "final report 1", "ür 7", "*.jpg", "*report*1?.pdf", r"/\d{3}\.(jpg|png)$/", "/^img.*7/"]
    {
        // Reading the text is part of what happens on a key press.
        check(&format!("filter {text}"), Duration::from_millis(16), || {
            Filter::new(text).unwrap().apply(&items, &sorted, Show::default(), &|| false).unwrap();
        });
    }
}

#[test]
fn a_million_items_are_selected_in_time() {
    // Steps of a large prime visit every item once, far apart, as in a sorted folder.
    let rows: Vec<usize> = (0..1_000_000).map(|row| row * 611_953 % 1_000_000).collect();
    let limit = Duration::from_millis(50);
    check("select all", limit, || Selection::default().all(&rows));
    check("range", limit, || Selection::default().range(&rows, 999_999, false));
    check("invert", limit, || Selection::default().invert(&rows));
    let mut all = Selection::default();
    all.start_box(false);
    check("box", limit, || all.drag_box(&rows, 0..1_000_000));
    check("keep visible", limit, || all.keep_visible(&rows));
    assert_eq!(all.count(), 1_000_000);
}
