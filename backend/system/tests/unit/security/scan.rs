use super::*;
use crate::folders::test_folder::TestFolder;

#[test]
fn the_answer_of_defender_is_understood() {
    let clean = "Scan starting...\r\nScan finished.\r\nScanning C:\\a found no threats.\r\n";
    assert_eq!(verdict(0, clean), Ok(Verdict::Clean));
    assert_eq!(verdict(2, "Scanning C:\\a found 1 threats.\r\n"), Ok(Verdict::Dangerous));
    assert_eq!(verdict(2, "CmdTool: Failed with hr = 0x80508023. Check log"), Err(ScanError::Failed));
    assert_eq!(verdict(2, "CmdTool: Failed with hr = 0x800106BA."), Err(ScanError::NoAntivirus));
    assert_eq!(verdict(1, ""), Err(ScanError::Failed));
}

#[test]
fn a_clean_file_is_clean() {
    let folder = TestFolder::new();
    let file = folder.file("-File & calc.txt");
    let plain = PathBuf::from(file.to_str().unwrap().trim_start_matches(r"\\?\"));
    match scan(&plain, &|| false) {
        // Not every PC has Defender running.
        Ok(verdict) => assert_eq!(verdict, Verdict::Clean),
        Err(error) => assert_eq!(error, ScanError::NoAntivirus),
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), "test");
}

#[test]
fn a_scan_can_be_stopped_and_needs_a_file() {
    let folder = TestFolder::new();
    let file = folder.file("a.txt");
    // Any program that takes its time.
    let ping = Path::new(r"C:\Windows\System32\cmd.exe");
    assert!(matches!(scan_with(ping, &file, &|| true), Err(ScanError::Cancelled) | Err(ScanError::Failed)));
    assert_eq!(scan(&folder.0.join("gone"), &|| false), Err(ScanError::NotFound));
    assert_eq!(scan(Path::new("a.txt"), &|| false), Err(ScanError::NotFound));
}
