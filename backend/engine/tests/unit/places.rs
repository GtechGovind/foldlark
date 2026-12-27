use std::path::PathBuf;

use super::*;

#[test]
fn the_names_of_windows_lead_to_our_pages() {
    for (text, place) in [
        ("shell:mycomputerfolder", Place::Tool(Tool::ThisPc)),
        (" ::{645FF040-5081-101B-9F08-00AA002F954E}", Place::RecycleBin),
        ("shell:Libraries", Place::Tool(Tool::Libraries)),
        ("shell:ControlPanelFolder", Place::Tool(Tool::ControlPanel)),
        ("shell:NetworkPlacesFolder", Place::Tool(Tool::Network)),
    ] {
        assert_eq!(known(text), Some(place));
    }
    assert_eq!(known("shell:Downloads"), None);
}

#[test]
fn a_typed_name_is_a_folder_a_page_or_nothing() {
    let find = |text: &str| Places.find(text.into()).unwrap().next_blocking().unwrap();
    let windows = PathBuf::from(std::env::var("SystemRoot").unwrap());
    let Typed::Here(Place::Folder(found)) = find("%SystemRoot%") else { panic!() };
    assert_eq!(found.to_string_lossy().to_lowercase(), windows.to_string_lossy().to_lowercase());
    assert!(matches!(find("shell:Desktop"), Typed::Here(Place::Folder(_))));
    assert_eq!(find("shell:MyComputerFolder"), Typed::Here(Place::Tool(Tool::ThisPc)));
    assert_eq!(find("shell:AppsFolder"), Typed::Elsewhere);
    assert_eq!(find("no such place at all"), Typed::Nothing);
}

#[test]
fn the_control_panel_is_listed_and_stops_when_told() {
    let running = Places.list(Tool::ControlPanel).unwrap();
    let mut items = Vec::new();
    loop {
        match running.next_blocking().unwrap() {
            PlaceEvent::Items(more) => items.extend(more),
            PlaceEvent::Done => break,
            PlaceEvent::Failed(code) => panic!("{code}"),
        }
    }
    assert!(items.len() > 3 && items.iter().all(|item| !item.name.is_empty() && !item.address.is_empty()));
    // A page of its own that has no such list.
    assert_eq!(Places.list(Tool::Changes).unwrap().next_blocking(), None);
}
