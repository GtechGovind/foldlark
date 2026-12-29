//! The page "Network" with a list of its own.

use std::time::{Duration, Instant};

use backend_core::{
    logs::ledger::{Ledger, Purpose},
    settings::KnownDevice,
};
use gpui::TestAppContext;

use super::Test;

/// What a screen reader is told about the connections.
fn lines(test: &mut Test) -> Vec<String> {
    test.cx.simulate_accessibility_activation();
    test.draw();
    let json = test.cx.update(|window, _| window.debug_a11y_tree_json()).unwrap();
    let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
    let nodes = tree["nodes"].as_object().unwrap().values().map(|node| &node["aria"]);
    let lines = nodes.filter(|node| node["role"] == "ListItem");
    lines.map(|node| node["label"].as_str().unwrap().to_owned()).collect()
}

fn until(test: &mut Test, count: usize) -> Vec<String> {
    let start = Instant::now();
    loop {
        let lines = lines(test);
        if lines.len() == count {
            return lines;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "{lines:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[gpui::test]
fn connections_are_listed_and_can_be_cleared(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let ledger = Ledger::new(&test.folder.0, "sharing");
    test.open("settings.network");
    assert!(until(&mut test, 0).is_empty() && test.sees("settings.connections.clear").is_none());
    let connection = ledger.connect("192.168.1.7", Purpose::Sharing);
    connection.sent(2048);
    drop(connection);
    let open = ledger.connect("example.org", Purpose::Update);
    test.open("settings.network");
    let lines = until(&mut test, 2);
    assert!(lines.iter().any(|line| line.starts_with("192.168.1.7, Sharing files, ") && line.ends_with("2.0 KB sent")));
    assert!(lines.iter().any(|line| line.starts_with("example.org") && line.ends_with("Connected")), "{lines:?}");
    test.click("settings.connections.clear");
    until(&mut test, 0);
    drop(open);
    assert!(ledger.read().unwrap().is_empty());
}

#[gpui::test]
fn a_remembered_device_can_be_trusted_and_forgotten(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.open("settings.network");
    assert!(test.sees("forget-device").is_none());
    let id = format!("settings-{}", std::process::id());
    let device = KnownDevice { id, name: "Laptop".into(), is_trusted: false };
    let new = device.clone();
    test.cx.update(|_, cx| crate::app::change_settings(move |settings| settings.known_devices.push(new), cx));
    test.open("settings.network");
    let now = |test: &mut Test| {
        test.cx.update(|_, cx| crate::app::Backend::engine(cx).settings.read(|settings| settings.known_devices.clone()))
    };
    test.click("switch-Save files from Laptop without asking");
    assert_eq!(now(&mut test), [KnownDevice { is_trusted: true, ..device }]);
    test.click("forget-device");
    assert!(now(&mut test).is_empty() && test.sees("forget-device").is_none());
}
