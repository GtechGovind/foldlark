use super::*;

fn places() -> ProtectedPlaces {
    ProtectedPlaces {
        system: vec![r"C:\Windows".into()],
        programs: vec![r"C:\Program Files".into(), r"C:\ProgramData".into()],
        user: vec![r"C:\Users\ann".into()],
    }
}

#[test]
fn folders_of_windows_stay_where_they_are() {
    let stays = |path: &str| must_stay(Path::new(path), &places());
    for path in
        [r"C:\", r"c:\WINDOWS", r"\\?\C:\Windows", r"C:\Users", r"C:\Users\ann", r"C:\Program Files\", r"D:\efi"]
    {
        assert!(stays(path), "{path}");
    }
    for path in [r"C:\Program Files\Tool", r"C:\Windows\Temp\x.txt", r"C:\Windows2", r"D:\Data"] {
        assert!(!stays(path), "{path}");
    }
}

#[test]
fn nobody_takes_what_belongs_to_windows() {
    let refused = |path: &str| belongs_to_windows(Path::new(path), &places());
    for path in [
        r"D:\",
        r"C:\Windows\System32\drivers",
        r"C:\windows.\x",
        r"C:\PROGRA~1\..\Windows",
        r"C:\ProgramData\a",
        r"C:\Boot\BCD",
    ] {
        assert!(refused(path), "{path}");
    }
    for path in [r"D:\Old PC\Users\ann", r"C:\Users\ann\file", r"C:\Tools"] {
        assert!(!refused(path), "{path}");
    }
}

#[test]
fn a_job_that_is_not_in_the_list_is_not_understood() {
    for text in [r#"{"Run":"cmd.exe"}"#, r#"{"New":{}}"#, "null", r#"{"GiveBack":-1}"#] {
        assert!(serde_json::from_str::<AdminWork>(text).is_err(), "{text}");
    }
    let work = AdminWork::GiveBack(7);
    assert_eq!(serde_json::from_str::<AdminWork>(&serde_json::to_string(&work).unwrap()).unwrap(), work);
}
