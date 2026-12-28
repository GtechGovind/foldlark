use super::*;

fn from(program: Option<&str>) -> CloudService {
    CloudService { root: r"C:\Users\me\Drive".into(), program: program.map(PathBuf::from) }
}

#[test]
fn an_add_on_belongs_to_the_service_when_it_lies_with_its_program() {
    let service = from(Some(r"C:\Program Files\Drive"));
    assert!(is_from(&service, Path::new(r"c:\program files\drive\26.1\Menu64.dll")));
    assert!(!is_from(&service, Path::new(r"C:\Program Files\Drive Tools\Menu64.dll")));
    assert!(!is_from(&service, Path::new(r"C:\Windows\System32\shell32.dll")));
    // The program of a package is somewhere inside its folder.
    let packed = from(Some(r"C:\Program Files\WindowsApps\Drive_1.0_x64\app"));
    assert!(is_from(&packed, Path::new(r"C:\Program Files\WindowsApps\Drive_1.0_x64")));
    assert!(!is_from(&from(None), Path::new(r"C:\Program Files\Drive\Menu64.dll")));
}

#[test]
fn files_outside_of_every_service_have_none() {
    let folder = crate::test_files::Temp::new();
    let target = Target { folder: folder.0.clone(), items: vec![folder.file("a.txt")], is_drop: false };
    assert_eq!(service(&target), None);
}

#[test]
fn the_file_of_a_class_is_read_from_the_registry() {
    // "Open with", a part of every Windows.
    let class = GUID::from_u128(0x09799afb_ad67_11d1_abcd_00c04fc30936);
    let file = file_of(&class, &Key::of_classes()).unwrap();
    assert!(file.extension().unwrap().eq_ignore_ascii_case("dll"), "{file:?}");
    assert_eq!(file_of(&GUID::from_u128(1), &Key::of_classes()), None);
}
