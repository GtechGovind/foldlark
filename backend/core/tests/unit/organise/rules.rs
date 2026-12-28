use std::time::{Duration, UNIX_EPOCH};

use super::*;

fn item(name: &str) -> Item {
    // December 28 2026, 23:30:05
    let modified = Some(UNIX_EPOCH + Duration::from_secs(1_798_500_605));
    Item { name: name.into(), kind: ItemKind::File, size: 1, modified, hidden: false, system: false, cloud_only: false }
}

fn rules(folder: &str, rules: &[(&str, &str)]) -> FolderRules {
    let rule = |(names, to): &(&str, &str)| SortRule { names: (*names).into(), to: (*to).into() };
    FolderRules { folder: folder.into(), as_they_arrive: false, rules: rules.iter().map(rule).collect() }
}

fn place(all: &[FolderRules], folder: &str, name: &str) -> Place {
    // An hour ahead, so it is the next day there.
    Sorter::new(all, &|_| 3600, &|path| path.to_owned()).place(Path::new(folder), &item(name))
}

fn goes(to: &str) -> Place {
    Place::Folder(to.into())
}

#[test]
fn the_first_rule_that_fits_decides() {
    let all =
        [rules(r"C:\in", &[("*.pdf invoice", "x"), ("*.pdf", r"D:\papers\{year}-{month}"), ("*", "other/{ending}")])];
    assert_eq!(place(&all, r"c:\IN\", "a.pdf"), goes(r"D:\papers\2026-12"));
    assert_eq!(place(&all, r"C:\in", "a.JPG"), goes(r"C:\in\other\jpg"));
    // It has no ending, so the last rule has no folder for it.
    assert_eq!(place(&all, r"C:\in", "README"), Place::Here);
    assert_eq!(place(&all, r"C:\elsewhere", "a.pdf"), Place::Here);
}

#[test]
fn a_file_that_would_come_back_stays() {
    let two = [rules(r"C:\a", &[("*.txt", r"C:\b")]), rules(r"C:\b", &[("*.txt", r"C:\A\"), ("*.pdf", r"C:\c")])];
    assert_eq!(place(&two, r"C:\a", "x.txt"), Place::Circle);
    assert_eq!(place(&two, r"C:\b", "x.txt"), Place::Circle);
    assert_eq!(place(&two, r"C:\b", "x.pdf"), goes(r"C:\c"));
    let three =
        [rules(r"C:\a", &[("*", r"C:\b")]), rules(r"C:\b", &[("*", r"C:\c")]), rules(r"C:\c", &[("*", r"C:\b")])];
    assert_eq!(place(&three, r"C:\a", "x"), Place::Circle);
    // A rule that leads into its own folder keeps the file there.
    assert_eq!(place(&[rules(r"C:\a", &[("*", r"C:\a")])], r"C:\a", "x"), Place::Here);
    // The same folder under another name.
    let real = |path: &Path| if path == Path::new(r"X:\link") { PathBuf::from(r"C:\a") } else { path.to_owned() };
    let linked = [rules(r"C:\a", &[("*", r"C:\b")]), rules(r"C:\b", &[("*", r"X:\link")])];
    assert_eq!(Sorter::new(&linked, &|_| 0, &real).place(Path::new(r"C:\a"), &item("x")), Place::Circle);
}

#[test]
fn a_rule_that_cannot_work_says_why_and_is_not_used() {
    let problem = |names: &str, to: &str| rules("", &[(names, to)]).rules[0].problem();
    assert_eq!(problem(" ", "x"), Some(RuleProblem::NoNames));
    assert_eq!(problem("/(/", "x"), Some(RuleProblem::BadRegex));
    assert_eq!(problem("*", ""), Some(RuleProblem::NoTarget));
    for bad in ["..", r"a\..\..\b", "C:a", r"\a", "a?b", "con", r"C:\a|b", "."] {
        assert_eq!(problem("*", bad), Some(RuleProblem::BadTarget), "{bad}");
    }
    for good in ["a", "a/b", r"C:\", r"C:\{year}\{month}", r"\\server\share\x", "{ending} files"] {
        assert_eq!(problem("*", good), None, "{good}");
    }
    assert_eq!(place(&[rules(r"C:\a", &[("*", ".."), ("*", "b")])], r"C:\a", "x"), goes(r"C:\a\b"));
}

#[test]
fn files_that_are_still_written_or_belong_to_windows_stay() {
    let nothing = |_: &str| false;
    assert!(is_sortable(&item("a.pdf"), &nothing));
    assert!(!is_sortable(&item("a.pdf.CRDOWNLOAD"), &nothing));
    assert!(!is_sortable(&Item { hidden: true, ..item("desktop.ini") }, &nothing));
    assert!(!is_sortable(&Item { kind: ItemKind::Folder, ..item("a") }, &nothing));
    let empty = Item { size: 0, ..item("a.pdf") };
    assert!(is_sortable(&empty, &nothing) && !is_sortable(&empty, &|name| name == "a.pdf.part"));
}
