use super::*;

const NOW: u64 = 1_709_209_815;

fn shown(entry: Option<Entry>) -> String {
    let Some(entry) = entry else { return "nothing".into() };
    let time = entry.modified.map(|time| crate::time::compact(crate::time::seconds_of(time)));
    let kind = if entry.kind == ItemKind::Folder { "folder" } else { "file" };
    let mode = entry.mode.map(|mode| format!(" {mode:o}")).unwrap_or_default();
    let link = if entry.is_link { " link" } else { "" };
    format!("{kind} {:?} {} {}{mode}{link}", entry.name, entry.size, time.unwrap_or_default())
}

#[test]
fn modern_lines() {
    let line = |text: &str| shown(fact_line(text.as_bytes()));
    assert_eq!(
        line("Type=file;Size=12;Modify=20240102030405.123;UNIX.mode=0644; a  name"),
        "file \"a  name\" 12 20240102030405 644"
    );
    assert_eq!(line("type=dir;modify=20240102030405; b"), "folder \"b\" 0 20240102030405");
    for text in ["type=cdir; .", "type=pdir; ..", "type=file; ..", "size=1; a", "", "type=file;"] {
        assert_eq!(line(text), "nothing", "{text}");
    }
    assert_eq!(line("type=file;modify=99999999999999;size=x; ü"), "file \"ü\" 0 ");
}

#[test]
fn old_lines() {
    let line = |text: &str| shown(old_line(text.as_bytes(), NOW));
    assert_eq!(
        line("-rw-r--r--   1 owner group   1234 Jan  2 03:04 a  name"),
        "file \"a  name\" 1234 20240102030400 644"
    );
    // Later than now, so it is from last year.
    assert_eq!(line("drwxr-xr-x 2 o g 4096 Dec 24 18:00 b"), "folder \"b\" 0 20231224180000 755");
    assert_eq!(line("lrwxrwxrwx 1 o g 5 Jan  2  2020 c -> b/d"), "file \"c\" 5 20200102000000 777 link");
    assert_eq!(line("-rw-r--r-- 1 o 7 Mar 1 2020 no group"), "file \"no group\" 7 20200301000000 644");
    assert_eq!(line("01-02-24  03:04PM       <DIR>          a name"), "folder \"a name\" 0 20240102150400");
    assert_eq!(line("01-02-2024  12:04AM  99 x.txt"), "file \"x.txt\" 99 20240102000400");
    for text in ["", "total 12", "drwxr-xr-x 2 o g 4096 Dec 24 18:00 ..", "-rw", "1", "-rw-r--r-- 1 o g 1 Foo 1 1 a"] {
        assert_eq!(line(text), "nothing", "{text}");
    }
}
