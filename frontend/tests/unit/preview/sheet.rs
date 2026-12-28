use std::{path::Path, time::Duration};

use super::*;

#[test]
fn only_what_the_file_says_is_on_the_sheet() {
    let names: Vec<_> = PARTS.iter().flat_map(|(_, lines)| lines.iter().map(|(_, name)| *name)).collect();
    let details = names.iter().map(|name| match *name {
        "System.Photo.CameraModel" => "Kiwi 5".to_string(),
        "System.Title" => "Beach".to_string(),
        _ => String::new(),
    });
    let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(20_000 * 86_400);
    let sheet = Sheet { size: 2048, created: None, modified: Some(modified), details: details.collect() };
    let parts = parts(Path::new(r"C:\photos\a.jpg"), &sheet, &|_| 0);
    let words: Vec<_> = parts
        .iter()
        .map(|part| (part.title, part.lines.iter().map(|(_, shown)| shown.to_string()).collect::<Vec<_>>().join("|")))
        .collect();
    assert_eq!(
        words,
        [
            ("preview.sheet.camera", "Kiwi 5".to_string()),
            ("preview.sheet.about", "Beach".into()),
            ("preview.sheet.file", "2.0 KB|4 Oct 2024, 00:00|C:\\photos".into()),
        ]
    );
}

#[test]
fn every_text_of_the_sheet_is_in_the_language_file() {
    for (title, lines) in PARTS {
        assert_ne!(t(title), title);
        lines.iter().for_each(|(label, _)| assert_ne!(t(label), *label));
    }
}
