use std::time::{Duration, UNIX_EPOCH};

use super::*;

fn photo(name: &str, size: u64, taken: Option<Taken>) -> PhotoDate {
    let modified = Some(UNIX_EPOCH + Duration::from_secs(1_700_000_000));
    PhotoDate { path: format!(r"C:\Photos\{name}").into(), size, modified, taken }
}

#[test]
fn a_date_is_kept_until_the_file_changes_or_goes() {
    let store = Store::in_memory().unwrap();
    let known = |photo: &PhotoDate| store.photo_dates().unwrap().take(photo);
    let (one, two) = (photo("one.jpg", 10, Some(1_700_000_000)), photo("Übersee.jpg", 20, None));
    store.save_photo_dates(&[one.clone(), two.clone()]).unwrap();
    assert_eq!(known(&one), Some(Some(1_700_000_000)));
    assert_eq!(known(&two), Some(None), "it was read and says nothing");
    assert_eq!(known(&PhotoDate { size: 11, ..one.clone() }), None);
    assert_eq!(known(&PhotoDate { modified: None, ..one.clone() }), None);
    assert_eq!(known(&photo("three.jpg", 10, None)), None);

    let changed = PhotoDate { size: 11, taken: None, ..one };
    store.save_photo_dates(std::slice::from_ref(&changed)).unwrap();
    assert_eq!(known(&changed), Some(None));
    let mut all = store.photo_dates().unwrap();
    all.take(&changed);
    let gone = all.rest();
    assert_eq!(gone, std::slice::from_ref(&two.path));
    store.forget_photo_dates(&gone).unwrap();
    assert_eq!(known(&two), None);
}
