use super::*;

#[test]
fn programs_that_look_like_something_else_are_found() {
    for name in ["photo.jpg.exe", "Bill.PDF.Scr", "letter.docx .js", "photo          .exe", "song.mp3.bat"] {
        assert_eq!(disguise(name), Some(Disguise::Program), "{name}");
    }
    for name in ["photo_\u{202e}gpj.exe", "a\u{202d}b.txt", "x\u{2066}gpj.exe", "\u{202b}note.txt"] {
        assert_eq!(disguise(name), Some(Disguise::TurnedLetters), "{name:?}");
    }
}

#[test]
fn honest_names_are_left_alone() {
    let names = [
        "photo.jpg",
        "setup.exe",
        "www.example.com",
        "jquery.min.js",
        "archive.tar.gz",
        "report.pdf.lnk",
        "v1.2.exe",
        "notes 2026.12.txt",
        "exe",
        ".exe",
        "",
        "a b.exe",
        "photo.exe.jpg",
        // Arabic and Hebrew, also with the signs that keep numbers in order.
        "صورة العائلة.jpg",
        "תמונה.exe",
        "חשבון\u{200f} 12.pdf",
        "\u{202b}רשימה (2)\u{202c}.txt",
        "ملف\u{2067}12\u{2069}.pdf",
    ];
    for name in names {
        assert_eq!(disguise(name), None, "{name:?}");
    }
}
