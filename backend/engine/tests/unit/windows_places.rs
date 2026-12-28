use super::*;
use crate::{Shared, archives::Archives};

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
fn the_control_panel_is_listed_and_stops_when_told() {
    let shared = Shared::new(&std::env::temp_dir());
    let places = Places::new(&shared, &Archives::new(&shared));
    let running = places.list(&Tool::ControlPanel).unwrap();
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
    assert_eq!(places.list(&Tool::Changes).unwrap().next_blocking(), None);
}
