//! Every kind that can be read or made, with programs of Windows as the other side.

use std::{fs, path::Path, process::Command};

use plugin_api::archives::{Format, How, Level, Password, Question};

use crate::build::{Folder, all, ask, list, pack, rar, tar, unpack, zip};

fn how(format: Format) -> How {
    How { format, level: Level::Normal, password: None, part_size: None }
}

/// A program of Windows by its full path, in `folder`.
fn windows(program: &str, folder: &Path, arguments: &[&str]) {
    let path = Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32").join(program);
    let done = Command::new(path).current_dir(folder).args(arguments).output().unwrap();
    assert!(done.status.success(), "{program} {arguments:?}: {done:?}");
}

#[test]
fn what_is_made_can_be_read_by_us_and_by_windows() {
    let folder = Folder::new();
    folder.file("in/one.txt", "one");
    folder.file("in/grüße/straße.txt", "two");
    folder.file("in/empty.txt", "");
    folder.empty("in/nothing");
    let from = folder.0.join("in");
    let before = all(&from);
    for format in [Format::Zip, Format::SevenZip, Format::TarZst] {
        for level in [Level::Fast, Level::Normal, Level::Small] {
            let name = format!("{level:?}{}", format.ending());
            let archive = folder.0.join(&name);
            let told = pack(&[(&from, "in")], &archive, How { level, ..how(format) });
            assert_eq!((told.answer.unwrap().files, told.left_out.len()), (3, 0));
            assert!(list(&archive).answer.unwrap().can_change);
            let ours = folder.empty(&format!("{name} ours"));
            unpack(&archive, &ours).answer.unwrap();
            assert_eq!(all(&ours.join("in")), before, "{name}");
            let theirs = folder.empty(&format!("{name} theirs"));
            windows("tar.exe", &theirs, &["-xf", archive.to_str().unwrap()]);
            assert_eq!(all(&theirs.join("in")), before, "{name}");
        }
    }
}

#[test]
fn names_in_any_letters_survive() {
    let folder = Folder::new();
    let from = folder.file("日本 😀.txt", "x");
    for format in [Format::Zip, Format::SevenZip, Format::TarZst] {
        let archive = folder.0.join(format!("a{}", format.ending()));
        pack(&[(&from, "日本 😀.txt")], &archive, how(format)).answer.unwrap();
        assert_eq!(list(&archive).entries[0].name, "日本 😀.txt");
    }
    // The sign in a zip that says so to every other program.
    assert_eq!(fs::read(folder.0.join("a.zip")).unwrap()[7] & 8, 8);
}

#[test]
fn reads_what_windows_makes() {
    let folder = Folder::new();
    folder.file("one.txt", "one");
    folder.file("sub/two.txt", "two");
    for (name, option) in [
        ("a.tar", "-cf"),
        ("a.tar.gz", "-czf"),
        ("a.tar.bz2", "-cjf"),
        ("a.tar.xz", "-cJf"),
        ("a.zip", "-caf"),
        ("a.7z", "-caf"),
        ("a.iso", "-caf"),
    ] {
        let mut arguments = vec![option, name, "one.txt", "sub"];
        if name == "a.iso" {
            arguments.splice(0..1, ["--format=iso9660", "-cf"]);
        }
        windows("tar.exe", &folder.0, &arguments);
        let to = folder.empty(&format!("{name} out"));
        assert_eq!(unpack(&folder.0.join(name), &to).answer.unwrap().files, 2, "{name}");
        assert_eq!(fs::read_to_string(to.join("sub/two.txt")).unwrap(), "two", "{name}");
    }
    windows("makecab.exe", &folder.0, &["one.txt", "a.cab"]);
    let to = folder.empty("cab out");
    unpack(&folder.0.join("a.cab"), &to).answer.unwrap();
    assert_eq!(all(&to)["one.txt"], "one");
    assert!(!list(&folder.0.join("a.cab")).answer.unwrap().can_change);
}

#[test]
fn reads_rar_and_single_packed_files() {
    let folder = Folder::new();
    let archive = folder.file("a.rar", rar("dir/hello.txt", "hello"));
    let to = folder.empty("out");
    unpack(&archive, &to).answer.unwrap();
    assert_eq!(all(&to)["dir/hello.txt"], "hello");
    assert!(!list(&archive).answer.unwrap().can_change);

    // A gzip file whose content is stored: header, one last block, checksum and size.
    let text = b"just text";
    let mut gzip = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3, 1, 9, 0, 0xf6, 0xff];
    gzip.extend(text);
    gzip.extend(crate::build::crc(text).to_le_bytes());
    gzip.extend(9_u32.to_le_bytes());
    let archive = folder.file("notes.txt.gz", gzip);
    assert_eq!(list(&archive).entries[0].name, "notes.txt");
    let to = folder.empty("gz out");
    unpack(&archive, &to).answer.unwrap();
    assert_eq!(all(&to)["notes.txt"], "just text");
}

#[test]
fn takes_out_only_what_is_wanted() {
    let folder = Folder::new();
    let archive =
        folder.file("a.tar", tar(&[(b'0', "a/b/1.txt", "1"), (b'0', "a/c/2.txt", "2"), (b'0', "3.txt", "3")]));
    let to = folder.empty("out");
    let told = ask(Question::Unpack {
        archive,
        only: Some(vec!["a/b".into()]),
        inside: "a".into(),
        to: to.clone(),
        password: None,
        allow_large: false,
    });
    assert_eq!(told.answer.unwrap().files, 1);
    assert_eq!(all(&to).into_keys().collect::<Vec<_>>(), ["b/", "b/1.txt"]);
}

#[test]
fn old_names_without_letters_code_are_readable() {
    let folder = Folder::new();
    // "ü" in the letters of the old command line, which differ from PC to PC.
    let archive = folder.file("a.zip", zip(&[(b"gr\x81n.txt", "x", None)]));
    let name = &list(&archive).entries[0].name;
    assert!(name.starts_with("gr") && name.ends_with("n.txt") && !name.contains('\u{fffd}'), "{name}");
}

#[test]
fn a_password_locks_a_zip() {
    let folder = Folder::new();
    let from = folder.file("secret.txt", "very secret");
    let archive = folder.0.join("a.zip");
    let password = Some(Password("pässword 1".into()));
    pack(&[(&from, "secret.txt")], &archive, How { password: password.clone(), ..how(Format::Zip) }).answer.unwrap();
    assert!(!fs::read(&archive).unwrap().windows(11).any(|bytes| bytes == b"very secret"));
    assert!(list(&archive).entries[0].locked);
    let to = folder.empty("out");
    let open = |password: Option<Password>| {
        ask(Question::Unpack {
            archive: archive.clone(),
            only: None,
            inside: String::new(),
            to: to.clone(),
            password,
            allow_large: false,
        })
        .answer
    };
    assert_eq!(open(None), Err("archive_password"));
    assert_eq!(open(Some(Password("wrong".into()))), Err("archive_wrong_password"));
    assert_eq!(all(&to).len(), 0);
    open(password.clone()).unwrap();
    assert_eq!(all(&to)["secret.txt"], "very secret");

    let test = |password| ask(Question::Test { archive: archive.clone(), password }).answer;
    assert_eq!(test(None), Err("archive_password"));
    assert_eq!(test(password.clone()).unwrap().files, 1);
    // Better no archive than one that only seems to be locked.
    for format in [Format::SevenZip, Format::TarZst] {
        let how = How { password: password.clone(), ..how(format) };
        assert_eq!(pack(&[(&from, "a")], &folder.0.join("b"), how).answer, Err("archive_cannot_lock"));
        let _ = fs::remove_file(folder.0.join("b"));
    }
}

#[test]
fn parts_belong_together() {
    let folder = Folder::new();
    // Does not pack well, so there really are several parts.
    let mut state = 1_u32;
    let noise: Vec<u8> = (0..40_000)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect();
    let from = folder.file("noise.bin", &noise);
    for format in [Format::Zip, Format::SevenZip, Format::TarZst] {
        let name = format!("a{}", format.ending());
        pack(&[(&from, "noise.bin")], &folder.0.join(&name), How { part_size: Some(5_000), ..how(format) })
            .answer
            .unwrap();
        let first = folder.0.join(format!("{name}.001"));
        assert_eq!(fs::metadata(&first).unwrap().len(), 5_000);
        assert!(!list(&first).answer.unwrap().can_change);
        let to = folder.empty(&format!("{name} out"));
        unpack(&first, &to).answer.unwrap();
        assert_eq!(fs::read(to.join("noise.bin")).unwrap(), noise);

        fs::remove_file(folder.0.join(format!("{name}.002"))).unwrap();
        assert_eq!(list(&first).answer, Err("archive_part_missing"));
    }
}

#[test]
fn a_damaged_file_is_named_and_the_others_are_fine() {
    let folder = Folder::new();
    let mut bytes = zip(&[(b"good.txt", "good", None), (b"bad.txt", "broken", None), (b"last.txt", "last", None)]);
    let at = bytes.windows(6).position(|bytes| bytes == b"broken").unwrap();
    bytes[at] = b'X';
    let archive = folder.file("a.zip", bytes);
    let told = ask(Question::Test { archive: archive.clone(), password: None });
    assert_eq!(told.answer.unwrap().files, 2);
    assert_eq!(told.left_out, [("bad.txt".into(), "archive_damaged".into())]);
    let to = folder.empty("out");
    let told = unpack(&archive, &to);
    assert_eq!(told.left_out.len(), 1);
    assert_eq!(all(&to).into_keys().collect::<Vec<_>>(), ["good.txt", "last.txt"]);
}
