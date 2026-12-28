use super::*;

#[test]
fn windows_names_lead_to_their_folders() {
    let names = special_names();
    for name in ["shell:Startup", "shell:Fonts", "shell:SendTo"] {
        assert!(names.iter().any(|known| known == name), "{name}");
    }
    assert!(names.iter().all(|name| name.starts_with("shell:")));
    let Some(Special::Folder(folder)) = special_place("shell:Windows") else { panic!("no folder") };
    assert!(folder.join("explorer.exe").exists());
    assert_eq!(special_place("shell:no such name"), None);
    assert_eq!(special_place("shell:ControlPanelFolder"), Some(Special::Other));
}
