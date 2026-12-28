use super::*;

#[test]
fn letters_with_a_meaning_are_only_letters() {
    let folder = Path::new(r"C:\it's here\");
    assert_eq!(
        query(&["50%", "o'neil_[a]"], Area::Below(folder), 7),
        "SELECT TOP 7 System.ItemUrl FROM SystemIndex WHERE SCOPE='file:C:/it''s here/' \
         AND System.FileName LIKE '%50[%]%' AND System.FileName LIKE '%o''neil[_][[]a]%' \
         ORDER BY System.DateModified DESC"
    );
    assert!(query(&["a"], Area::Everywhere, 7).contains("SCOPE='file:' AND"));
    assert!(query(&["a"], Area::Folder(Path::new(r"C:\")), 7).contains("DIRECTORY='file:C:/'"));
    assert_eq!(path("file:C:/a/b c.txt"), Some(r"C:\a\b c.txt".into()));
    assert_eq!(path("mapi://a"), None);
}

#[test]
fn windows_answers_or_says_that_it_is_not_running() {
    // The names are the owner's own, so only numbers are looked at.
    match ask_windows_search(&["a"], Area::Everywhere, 5) {
        Ok(found) => {
            assert!(found.len() <= 5);
            assert!(found.iter().all(|path| path.has_root()));
            println!("Windows Search answered with {} paths", found.len());
        }
        Err(code) => assert_eq!(code, "not_running"),
    }
    assert_eq!(ask_windows_search(&["]'; '%_["], Area::Everywhere, 5).map(|found| found.len()).unwrap_or(0), 0);
}
