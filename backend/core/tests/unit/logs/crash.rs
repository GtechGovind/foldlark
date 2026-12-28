use super::*;

const SECRET: &str = r"C:\Users\Someone\Holiday in Rome\letter to Anna.docx";

#[test]
fn a_file_name_in_a_message_is_never_in_the_report() {
    let messages = [
        format!("called `Result::unwrap()` on an `Err` value: NotFound({SECRET:?})"),
        format!("cannot open {SECRET}"),
        format!("index out of bounds: the len is {SECRET}"),
        format!("byte index 3 is not a char boundary; it is inside 'é' (bytes 2..4) of `{SECRET}`"),
        "Holiday in Rome".into(),
        "index out of bounds: the len is 3 but the index is Müller".into(),
    ];
    for message in &messages {
        let cause = Cause::Panic { message: made(message), file: "frontend\\src\\files\\mod.rs", line: 7 };
        let report = Crash { version: "0.1.0", cause, stack: &[] }.to_string();
        for part in ["Someone", "Rome", "Anna", "docx", "Müller"] {
            assert!(!report.contains(part), "{report}");
        }
    }
}

#[test]
fn a_report_says_what_and_where() {
    let message = made("index out of bounds: the len is 3 but the index is 5");
    let file = r"C:\Users\Builder\.cargo\registry\src\index.crates.io-1949\gpui-0.3.0\src\window.rs";
    let crash = Crash { version: "1.2.3", cause: Cause::Panic { message, file, line: 70 }, stack: &[Some(255), None] };
    assert_eq!(
        crash.to_string(),
        "version: 1.2.3\nmessage: index out of bounds: the len is 3 but the index is 5\n\
         place: gpui-0.3.0\\src\\window.rs:70\nat: Foldlark+0xFF\nat: outside\n"
    );
    let crash = Crash { version: "1.2.3", cause: Cause::Windows { code: 0xC000_0005 }, stack: &[] };
    assert_eq!(crash.to_string(), "version: 1.2.3\ncode: 0xC0000005\n");
    assert_eq!(made("called `Result::unwrap()` on an `Err` value: 3").0, BEGINNINGS[0]);
    assert_eq!(fixed("the list is empty").0, "the list is empty");
}

#[test]
fn source_files_lose_the_folders_of_the_building_pc() {
    assert_eq!(in_source("frontend\\src\\app\\mod.rs"), "frontend\\src\\app\\mod.rs");
    assert_eq!(in_source("/rustc/abc/library/core/src/option.rs"), "core/src/option.rs");
    assert_eq!(in_source(r"D:\work\build.rs"), "build.rs");
}

#[test]
fn a_new_report_gets_its_date_and_only_the_newest_stay() {
    let folder = std::env::temp_dir().join(format!("crash-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    assert!(!found(&folder).unwrap());
    for old in 1..=6 {
        fs::write(folder.join(format!("crash-2020-01-0{old}T00-00-00.000Z.txt")), "old").unwrap();
    }
    fs::write(folder.join("app.log"), "{}").unwrap();
    fs::write(folder.join(NEW), "newest").unwrap();
    assert!(found(&folder).unwrap() && !found(&folder).unwrap());
    let reports = reports(&folder).unwrap();
    assert_eq!(reports.len(), KEEP);
    assert_eq!(fs::read_to_string(reports.last().unwrap()).unwrap(), "newest");
    assert!(folder.join("app.log").exists() && !folder.join(NEW).exists());
    fs::remove_dir_all(&folder).unwrap();
}
