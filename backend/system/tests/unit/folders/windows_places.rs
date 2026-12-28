use super::*;

fn all(address: &str) -> Vec<PlaceItem> {
    let mut items = Vec::new();
    list_place(address, &mut |item| {
        items.push(item);
        true
    })
    .unwrap();
    items
}

#[test]
fn this_pc_has_the_drive_of_windows_and_the_control_panel_has_no_folders() {
    let windows = PathBuf::from(std::env::var("SystemDrive").unwrap() + "\\");
    assert!(all("shell:MyComputerFolder").iter().any(|item| item.path.as_ref() == Some(&windows)));
    let panel = all("shell:ControlPanelFolder");
    assert!(!panel.is_empty() && panel.iter().all(|item| item.path.is_none()));
}

#[test]
fn it_stops_when_told_and_an_unknown_place_has_a_reason() {
    let mut count = 0;
    list_place("shell:ControlPanelFolder", &mut |_| {
        count += 1;
        false
    })
    .unwrap();
    assert_eq!(count, 1);
    assert!(list_place("shell:NoSuchPlace", &mut |_| true).is_err());
}

#[test]
fn what_stands_between_percent_signs_is_put_in() {
    use crate::folders::expand;
    assert_eq!(expand(r"%SystemDrive%\a"), std::env::var("SystemDrive").unwrap() + r"\a");
    assert_eq!(expand("%no_such_name%"), "%no_such_name%");
    assert_eq!(expand(""), "");
}
