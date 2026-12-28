//! The list of what is in an archive. No window is needed.

use plugin_api::archives::{Done, Entry};

use super::*;

fn listing(names: &[&str], problem: Option<&str>) -> Listing {
    let entry = |name: &&str| Entry {
        name: name.trim_end_matches('/').into(),
        folder: name.ends_with('/'),
        size: (!name.ends_with('/')).then_some(10),
        modified: None,
        locked: false,
        problem: None,
    };
    let mut entries: Vec<_> = names.iter().map(entry).collect();
    entries.extend(problem.map(|code| Entry { problem: Some(code.into()), ..entry(&"..\\evil.exe") }));
    Listing::of(&Contents::of(entries, Done::default()).unwrap())
}

#[test]
fn folders_come_first_with_their_content_below_them() {
    let listing = listing(&["z.txt", "b/two.txt", "b/a/deep.txt", "a.txt", "empty/"], None);
    let lines: Vec<_> = listing.lines.iter().map(|line| (line.depth, line.name.as_ref())).collect();
    let wanted = [(0, "b"), (1, "a"), (2, "deep.txt"), (1, "two.txt"), (0, "empty"), (0, "a.txt"), (0, "z.txt")];
    assert_eq!(lines, wanted);
    assert_eq!(listing.facts(), "4 files, 3 folders, 40 bytes when extracted");
}

#[test]
fn what_will_be_left_out_is_said_first() {
    let listing = listing(&["a.txt"], Some("archive_unsafe_name"));
    assert_eq!(listing.lines[0].problem, Some("archive_unsafe_name"));
    assert_eq!(listing.facts(), "1 file, 10 bytes when extracted, 1 will be left out");
}

#[test]
fn a_very_long_list_ends_with_the_number_of_the_others() {
    let names: Vec<_> = (0..6000).map(|number| format!("{number:05}.txt")).collect();
    let listing = listing(&names.iter().map(String::as_str).collect::<Vec<_>>(), None);
    assert_eq!((listing.lines.len(), listing.more), (MOST, 1000));
}

#[test]
fn an_empty_archive_has_no_lines() {
    let listing = listing(&[], None);
    assert_eq!((listing.lines.len(), listing.more, listing.facts()), (0, 0, String::new()));
}
