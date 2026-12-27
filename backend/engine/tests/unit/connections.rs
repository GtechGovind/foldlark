use backend_core::logs::ledger::Purpose;

use super::*;

#[test]
fn the_list_is_read_and_cleared() {
    let folder = std::env::temp_dir().join(format!("explorer-connections-{}", std::process::id()));
    let connections = Connections::new(&Shared::new(&folder));
    let read = || connections.read().unwrap().next_blocking().unwrap().unwrap();
    assert!(read().is_empty());
    connections.0.connect("example.org", Purpose::Update).received(9);
    assert_eq!(read()[0].received, 9);
    connections.clear().unwrap().next_blocking().unwrap().unwrap();
    assert!(read().is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}
