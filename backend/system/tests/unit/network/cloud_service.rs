//! Never writes to the registry, so the services are made up.

use super::*;

fn service(root: &str, icon: &str) -> CloudService {
    CloudService { root: root.into(), program: program_folder(icon) }
}

#[test]
fn a_file_belongs_to_the_closest_service() {
    let services = || {
        vec![
            service(r"C:\Users\me\Drive", r"C:\Program Files\Drive\Drive.exe,-5"),
            service(r"C:\Users\me\Drive\Inner", r"C:\Program Files\Inner\Inner.exe"),
        ]
    };
    let found = |path: &str| closest(services(), Path::new(path)).map(|service| service.root);
    assert_eq!(found(r"c:\users\ME\drive\a.txt"), Some(r"C:\Users\me\Drive".into()));
    assert_eq!(found(r"C:\Users\me\Drive\Inner\a.txt"), Some(r"C:\Users\me\Drive\Inner".into()));
    assert_eq!(found(r"C:\Users\me\Drive two\a.txt"), None, "only whole names count");
}

#[test]
fn the_icon_says_where_the_program_is() {
    let folder = |icon: &str| program_folder(icon).map(|folder| folder.to_string_lossy().into_owned());
    assert_eq!(folder(r"C:\Program Files\Drive\Drive.exe,-5").as_deref(), Some(r"C:\Program Files\Drive"));
    assert_eq!(folder(r#""C:\Program Files\Drive\Drive.exe",0"#).as_deref(), Some(r"C:\Program Files\Drive"));
    // An icon of Windows says nothing about the service, and neither does a folder with all programs.
    for icon in [r"%SystemRoot%\system32\imageres.dll,-1043", r"C:\Program Files\drive.ico", "drive.ico", ""] {
        assert_eq!(folder(icon), None, "{icon}");
    }
}

#[test]
fn a_folder_that_no_service_has_is_told_apart() {
    assert_eq!(cloud_service(Path::new(r"Z:\no such folder")), None);
}
