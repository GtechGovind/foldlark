use super::*;

// Names of the owner's apps must never be printed, so checks give only numbers.

fn all_apps() -> Vec<App> {
    let mut apps = Vec::new();
    list_apps(&|| false, &mut |batch| apps.extend(batch)).unwrap();
    apps
}

#[test]
fn apps_have_a_name_and_a_launch_id_and_the_first_have_icons() {
    let apps = all_apps();
    assert!(apps.len() > 5);
    assert!(apps.iter().all(|app| !app.name.is_empty() && !app.launch_id.is_empty()));
    for app in apps.iter().take(5) {
        let icon = load_app_icon(&app.launch_id, 48).unwrap();
        assert!(icon.width <= 48 && icon.height <= 48);
        assert!(icon.rgba.chunks(4).any(|pixel| pixel[3] > 0));
    }
}

#[test]
fn stopping_ends_the_list() {
    let mut batches = 0;
    list_apps(&|| true, &mut |_| batches += 1).unwrap();
    assert_eq!(batches, 0);
}

#[test]
fn a_removed_app_has_no_icon_but_does_no_harm() {
    assert_eq!(load_app_icon("No.Such.App_0!App", 48), Err(MediaError::NotFound));
}
