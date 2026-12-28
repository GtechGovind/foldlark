use super::*;
use Section::{Collections, Drives, Elsewhere, Folders, Pinned, Tags};

fn order(sections: &Sections) -> [Section; 6] {
    sections.0.map(|shown| shown.section)
}

#[test]
fn changes_survive_a_restart() {
    let mut settings = Settings::default();
    let mut sections = Sections::read(&settings);
    assert_eq!(order(&sections), [Pinned, Drives, Elsewhere, Tags, Collections, Folders]);
    // The tree reads the disk, so nobody gets it unasked.
    assert!(sections.0.iter().all(|shown| shown.is_folded == (shown.section == Folders)));
    sections.move_to(Elsewhere, Pinned);
    sections.change(Drives, |shown| shown.is_folded = true);
    sections.change(Pinned, |shown| shown.is_hidden = true);
    assert_eq!(order(&sections), [Elsewhere, Pinned, Drives, Tags, Collections, Folders]);
    sections.write(&mut settings);
    assert_eq!(Sections::read(&settings), sections);
    // The keyboard jumps over what is hidden.
    assert_eq!(sections.neighbour(Drives, false), Some(Elsewhere));
    assert_eq!(sections.neighbour(Drives, true), Some(Tags));
    assert_eq!(sections.neighbour(Folders, true), None);
}

#[test]
fn a_strange_file_never_loses_or_doubles_a_section() {
    for strange in [
        json!("text"),
        json!([1, null, {"section": "gone"}]),
        json!([{"section": "drives", "folded": "yes"}, {"section": "drives", "hidden": true}]),
    ] {
        let mut settings = Settings::default();
        settings.other.insert(FIELD.into(), strange);
        let sections = Sections::read(&settings);
        for section in Section::ALL {
            assert_eq!(order(&sections).iter().filter(|other| **other == section).count(), 1);
        }
        assert!(sections.0.iter().all(|shown| shown.is_folded == (shown.section == Folders) && !shown.is_hidden));
    }
}
