use std::ffi::OsString;

use super::*;
use crate::drive::list::{Entry, FOLDER};

#[test]
fn what_is_hidden_or_belongs_to_windows_is_aside() {
    let mut names = Names::new();
    let mut add = |parent, name: &str, flags| {
        names.add(parent, &Entry { name: OsString::from(name), size: 0, modified: 0, flags, file: 0 }).unwrap()
    };
    let windows = add(ROOT, "Windows", FOLDER);
    let fonts = add(windows, "Fonts", FOLDER);
    let users = add(ROOT, "Users", FOLDER);
    let own = add(users, "Windows", FOLDER);
    let data = add(users, "AppData", FOLDER | HIDDEN);
    let deep = add(data, "Local", FOLDER);
    let aside = [windows, fonts, data, deep].map(|id| is_aside(&names, id));
    assert_eq!(aside, [true; 4]);
    assert_eq!([ROOT, users, own].map(|id| is_aside(&names, id)), [false; 3], "a folder of the user may have any name");
}
