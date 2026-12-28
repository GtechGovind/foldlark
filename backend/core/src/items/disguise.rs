//! Names that pretend: a program that looks like a photo, or letters that are shown the wrong way round.

/// How a name pretends to be something else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disguise {
    /// Such as `photo.jpg.exe`. It is a program.
    Program,
    /// Hidden signs turn some letters around, so `photo_gpj.exe` can be shown as `photo_exe.jpg`.
    TurnedLetters,
}

/// Windows runs these when they are opened.
const PROGRAMS: [&str; 19] = [
    "exe", "scr", "com", "pif", "bat", "cmd", "msi", "cpl", "hta", "jar", "js", "jse", "vbs", "vbe", "wsf", "wsh",
    "ps1", "reg", "msc",
];

/// What people open without a second thought.
const HARMLESS: [&str; 32] = [
    "jpg", "jpeg", "png", "gif", "bmp", "webp", "heic", "svg", "pdf", "txt", "rtf", "doc", "docx", "odt", "xls",
    "xlsx", "ods", "csv", "ppt", "pptx", "mp3", "wav", "flac", "m4a", "mp4", "mov", "avi", "mkv", "zip", "rar", "7z",
    "html",
];

/// So many spaces in front of an ending only push it out of sight.
const FAR: usize = 5;

/// Looks at the name only. Names in Arabic, Hebrew and other languages that run from right to left are fine.
pub fn disguise(name: &str) -> Option<Disguise> {
    let (rest, ending) = name.trim_end().rsplit_once('.').unwrap_or((name, ""));
    let is_program = is_one_of(&PROGRAMS, ending);
    let turns_always = |sign: char| matches!(sign, '\u{202d}' | '\u{202e}');
    // These also belong into honest texts that mix both directions.
    let turns = |sign: char| matches!(sign, '\u{202a}' | '\u{202b}' | '\u{2066}'..='\u{2068}');
    if name.contains(turns_always) || name.contains(turns) && (is_program || !name.contains(is_right_to_left)) {
        return Some(Disguise::TurnedLetters);
    }
    if !is_program {
        return None;
    }
    let before = rest.trim_end();
    let is_far = rest.chars().count() - before.chars().count() >= FAR;
    let looks_harmless = before.rsplit_once('.').is_some_and(|(_, ending)| is_one_of(&HARMLESS, ending.trim()));
    (is_far || looks_harmless).then_some(Disguise::Program)
}

fn is_one_of(endings: &[&str], ending: &str) -> bool {
    endings.iter().any(|known| known.eq_ignore_ascii_case(ending))
}

/// Hebrew, Arabic, Syriac, Thaana, N'Ko and the forms of their letters.
fn is_right_to_left(letter: char) -> bool {
    matches!(letter, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}')
}

#[cfg(test)]
#[path = "../../tests/unit/items/disguise.rs"]
mod tests;
