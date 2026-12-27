//! Archives that try to do harm.

use std::{cell::Cell, fs, fs::File};

use plugin_api::archives::{Format, How, Level, Part, Question};

use crate::build::{Folder, all, ask, list, pack, tar, unpack, zip};

#[test]
fn names_that_lead_out_write_nothing_outside() {
    let folder = Folder::new();
    let bad = [
        (r"..\..\evil.exe", "archive_unsafe_name"),
        ("../evil.exe", "archive_unsafe_name"),
        ("/evil.exe", "archive_unsafe_name"),
        (r"C:\evil.exe", "archive_unsafe_name"),
        ("C:evil.exe", "archive_unsafe_name"),
        (r"\\server\share\evil.exe", "archive_unsafe_name"),
        ("good.txt:evil.exe", "archive_unsafe_name"),
        ("CON", "archive_device_name"),
        ("sub/nul.txt", "archive_device_name"),
    ];
    let names: Vec<_> = bad.iter().map(|(name, _)| *name).chain(["good.txt"]).collect();
    let as_zip: Vec<_> = names.iter().map(|name| (name.as_bytes(), "x", None)).collect();
    let as_tar: Vec<_> = names.iter().map(|name| (b'0', *name, "x")).collect();
    for (name, archive) in [("a.zip", zip(&as_zip)), ("a.tar", tar(&as_tar))] {
        let archive = folder.file(name, archive);
        let listed = list(&archive);
        let problems = listed.entries.iter().filter_map(|entry| entry.problem.as_deref());
        assert_eq!(problems.collect::<Vec<_>>(), bad.map(|(_, code)| code), "{name}");

        let to = folder.empty(&format!("{name} out"));
        let told = unpack(&archive, &to);
        assert_eq!(told.answer.unwrap().files, 1);
        assert_eq!(told.left_out.iter().map(|(_, code)| code.as_str()).collect::<Vec<_>>(), bad.map(|(_, code)| code));
        assert_eq!(all(&to).into_iter().collect::<Vec<_>>(), [("good.txt".into(), "x".into())]);
    }
    // Only the two archives and the two folders with one file each.
    assert_eq!(folder.all().len(), 6, "{:?}", folder.all());
}

#[test]
fn links_never_lead_out() {
    let folder = Folder::new();
    folder.file("secret.txt", "secret");
    let archive = folder.file(
        "a.tar",
        tar(&[
            (b'2', "early", "real.txt"),
            (b'0', "real.txt", "real"),
            (b'2', "out", "../secret.txt"),
            // A folder that is a link, and a file that would go through it.
            (b'2', "door", ".."),
            (b'0', "door/evil.exe", "x"),
            (b'2', "circle", "circle"),
            (b'1', "same", "real.txt"),
            (b'1', "same out", "../secret.txt"),
            (b'2', "chain", "early"),
            (b'3', "device", ""),
        ]),
    );
    let to = folder.empty("out");
    let told = unpack(&archive, &to);
    let written = all(&to);
    for name in ["real.txt", "early", "same", "chain"] {
        assert_eq!(written[name], "real", "{name}");
        assert!(!fs::symlink_metadata(to.join(name)).unwrap().is_symlink());
    }
    assert_eq!(written.len(), 4, "{written:?}");
    let mut left: Vec<_> = told.left_out.iter().map(|(name, code)| (name.as_str(), code.as_str())).collect();
    left.sort_unstable();
    assert_eq!(
        left,
        [
            ("circle", "archive_link"),
            ("device", "archive_special"),
            ("door", "archive_link"),
            ("door/evil.exe", "archive_name_twice"),
            ("out", "archive_link"),
            ("same out", "archive_link"),
        ]
    );
}

#[test]
fn two_entries_with_one_name_are_both_kept() {
    let folder = Folder::new();
    let archive =
        folder.file("a.zip", zip(&[(b"a.txt", "one", None), (b"A.TXT", "two", None), (b"a.txt/b", "three", None)]));
    let names: Vec<_> = list(&archive).entries.into_iter().map(|entry| entry.name).collect();
    assert_eq!(names, ["a.txt", "A (2).TXT", "a.txt/b"]);
    let to = folder.empty("out");
    let told = unpack(&archive, &to);
    assert_eq!(all(&to).into_values().collect::<Vec<_>>(), ["two", "one"]);
    assert_eq!(told.left_out, [("a.txt/b".into(), "archive_name_twice".into())]);
}

#[test]
fn a_bomb_is_stopped_or_asked_about() {
    let folder = Folder::new();
    let zeros = folder.0.join("zeros");
    File::create(&zeros).unwrap().set_len(150 << 20).unwrap();
    for format in [Format::Zip, Format::TarZst] {
        let archive = folder.0.join(format!("bomb{}", format.ending()));
        let how = How { format, level: Level::Fast, password: None, part_size: None };
        pack(&[(&zeros, "zeros")], &archive, how).answer.unwrap();
        let to = folder.empty(&format!("out{}", format.ending()));
        assert_eq!(unpack(&archive, &to).answer, Err("archive_too_large"));
        // The cut-off file is gone.
        assert_eq!(all(&to).len(), 0);
        let told = ask(Question::Unpack {
            archive,
            only: None,
            inside: String::new(),
            to: to.clone(),
            password: None,
            allow_large: true,
        });
        assert_eq!(told.answer.unwrap().bytes, 150 << 20);
        assert_eq!(fs::metadata(to.join("zeros")).unwrap().len(), 150 << 20);
    }
}

#[test]
fn a_huge_claim_is_refused_before_writing() {
    let folder = Folder::new();
    let archive = folder.file("a.zip", zip(&[(b"a.txt", "small", Some(u32::MAX - 1))]));
    let to = folder.empty("out");
    assert_eq!(unpack(&archive, &to).answer, Err("archive_too_large"));
    assert_eq!(all(&to).len(), 0);
}

#[test]
fn stops_when_asked() {
    let folder = Folder::new();
    let zeros = folder.0.join("zeros");
    File::create(&zeros).unwrap().set_len(2 << 30).unwrap();
    let to = folder.0.join("a.zip");
    let question = |to| Question::Pack {
        items: vec![plugin_api::archives::Added {
            from: plugin_api::archives::Source::Disk(zeros.clone()),
            to: "zeros".into(),
        }],
        to,
        how: How { format: Format::Zip, level: Level::Fast, password: None, part_size: None },
    };
    let told = Cell::new(0);
    let answer = plugin_archives::answer(question(to), &|part| {
        assert!(matches!(part, Part::Progress(_)));
        told.set(told.get() + 1);
        told.get() < 3
    });
    assert_eq!((answer, told.get()), (Err("cancelled"), 3));
}

#[test]
fn rubbish_is_told_apart() {
    let folder = Folder::new();
    let to = folder.empty("out");
    for (name, content, code) in [
        ("empty.zip", &b""[..], "archive_unknown"),
        ("text.zip", b"This is only a text, and no archive at all.", "archive_unknown"),
        ("half.zip", &zip(&[(b"a.txt", "content", None)])[..45], "archive_unknown"),
    ] {
        let archive = folder.file(name, content);
        assert_eq!(list(&archive).answer, Err(code), "{name}");
        assert_eq!(unpack(&archive, &to).answer, Err(code), "{name}");
    }
    assert_eq!(list(&folder.0.join("none.zip")).answer, Err("not_found"));
}
