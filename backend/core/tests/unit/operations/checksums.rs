use super::*;

const SHA: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const MD5: &str = "900150983cd24fb0d6963f7d28e17f72";

fn one(line: &str, list: &str) -> Option<(String, String, Vec<HashKind>)> {
    let (found, others) = read_list(line, Path::new(list));
    assert_eq!(found.len() + others, 1, "{line}");
    let expected = found.into_iter().next()?;
    Some((expected.file.to_string_lossy().into_owned(), expected.hash, expected.kinds))
}

#[test]
fn every_common_form_is_read() {
    let both = vec![HashKind::Sha256, HashKind::Blake3];
    let is = |line: String, list: &str, name: &str, hash: &str, kinds: Vec<HashKind>| {
        assert_eq!(one(&line, list), Some((name.into(), hash.into(), kinds)), "{line}");
    };
    is(format!("{SHA}  my file.txt"), "list.txt", "my file.txt", SHA, both.clone());
    is(format!("{SHA} *sub/a.txt"), "SHA256SUMS", r"sub\a.txt", SHA, vec![HashKind::Sha256]);
    is(format!("{SHA}  ./a.txt"), "a.b3", "a.txt", SHA, vec![HashKind::Blake3]);
    is(format!("{}\ta.txt", MD5.to_uppercase()), "x", "a.txt", MD5, vec![HashKind::Md5]);
    is(format!("BLAKE3 (a (1) = b.txt) = {SHA}"), "x", "a (1) = b.txt", SHA, vec![HashKind::Blake3]);
    is(format!("MD5 (a.txt) = {MD5}"), "x", "a.txt", MD5, vec![HashKind::Md5]);
    is(SHA.into(), "disk.iso.sha256", "disk.iso", SHA, vec![HashKind::Sha256]);
    is(format!(r"\{SHA}  a\\b.txt"), "x.sha256", r"a\b.txt", SHA, vec![HashKind::Sha256]);
}

#[test]
fn wrong_lines_and_names_that_lead_outside_are_only_counted() {
    for name in [r"..\a", "sub/../../a", r"C:\a", "C:a", "/etc/a", r"\\server\share\a", "a.txt:b", "."] {
        assert_eq!(one(&format!("{SHA}  {name}"), "x"), None, "{name}");
    }
    assert_eq!(one("no checksum here", "x"), None);
    assert_eq!(one(&format!("{}  a", &SHA[1..]), "x"), None);
    assert_eq!(one(&format!("SHA256 (a) = {MD5}"), "x"), None);
    let text = format!("# made today\r\n; note\r\n\r\n{SHA}  a\r\nrubbish\r\n{SHA}  b\r\n");
    let (found, others) = read_list(&text, Path::new("x"));
    assert_eq!((found.len(), others), (2, 1));
    assert_eq!(found[0].file, Path::new("a"));
}

#[test]
fn what_is_written_can_be_read_again() {
    let text = write_list([(SHA, Path::new(r"sub\my file.txt")), (MD5, Path::new("b"))]);
    assert_eq!(text, format!("{SHA} *sub/my file.txt\n{MD5} *b\n"));
    let (found, others) = read_list(&text, Path::new("list.sha256"));
    assert_eq!(others, 0);
    assert_eq!(found[0].file, Path::new(r"sub\my file.txt"));
}

#[test]
fn lists_are_known_by_their_name() {
    let kinds = ["a.iso.SHA256", "sha256sums.txt", "x.b3", "MD5SUMS", "notes.txt", "sha256"]
        .map(|name| list_kind(Path::new(name)));
    use HashKind::*;
    assert_eq!(kinds, [Some(Sha256), Some(Sha256), Some(Blake3), Some(Md5), None, None]);
}

#[test]
fn a_list_goes_where_it_can_name_every_file() {
    let folder = |items: &[&str]| {
        let items: Vec<ItemPath> = items.iter().map(|item| (*item).into()).collect();
        list_folder(&items).map(Path::to_owned)
    };
    assert_eq!(folder(&[r"C:\a\x", r"C:\a\y"]), Some(r"C:\a".into()));
    assert_eq!(folder(&[r"C:\a\b\x", r"C:\a\c\y", r"C:\a\z"]), Some(r"C:\a".into()));
    assert_eq!((folder(&[r"C:\a\x", r"D:\a\x"]), folder(&[])), (None, None));
}
