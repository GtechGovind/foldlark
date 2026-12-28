use serde_json::{Value, json};

use super::*;

fn good() -> Value {
    json!({
        "interface": 1,
        "id": "example.lines",
        "name": "Lines",
        "version": "1.0",
        "program": "lines.exe",
        "wants": ["names", "read"],
        "actions": [{"id": "count", "name": "Count lines", "endings": ["txt"]}],
        "columns": [{"id": "lines", "name": "Lines"}],
        "viewers": [{"id": "log", "endings": ["log"]}],
    })
}

fn read(json: &Value) -> Result<Manifest, &'static str> {
    Manifest::read(json.to_string().as_bytes())
}

fn with(field: &str, value: Value) -> Result<Manifest, &'static str> {
    let mut json = good();
    json[field] = value;
    read(&json)
}

#[test]
fn a_good_one_is_read() {
    let manifest = read(&good()).unwrap();
    assert!(manifest.wants(Want::Read) && !manifest.wants(Want::Write));
    assert_eq!(manifest.actions[0].name, "Count lines");
    assert!(!manifest.actions[0].folders);
}

#[test]
fn what_is_not_known_means_no() {
    assert_eq!(with("wants", json!(["names", "network"])), Err("addon_unreadable"));
    assert_eq!(with("places", json!([])), Err("addon_unreadable"));
    assert_eq!(with("actions", json!([{"id": "a", "name": "A", "admin": true}])), Err("addon_unreadable"));
    // Said on its own, because a newer app helps.
    assert_eq!(with("interface", json!(2)), Err("addon_too_new"));
    assert_eq!(with("interface", json!(0)), Err("addon_unreadable"));
    assert_eq!(Manifest::read(b"no json"), Err("addon_unreadable"));
}

#[test]
fn nothing_in_it_leads_out_of_its_folder_or_looks_like_something_else() {
    for id in ["lines", "a..b", ".a", "a.", "A.b", "a/b.c", "..\\x.y", "con.x", "a b.c", "", &"a.b".repeat(20)] {
        assert!(with("id", json!(id)).is_err(), "{id}");
    }
    for version in ["", "..", ".", "1/2", "1\\..\\..", "1.", "nul", "1:2"] {
        assert!(with("version", json!(version)).is_err(), "{version}");
    }
    for program in ["lines.cmd", "..\\lines.exe", "C:\\lines.exe", ".exe", "a:b.exe", "con.exe", "x/lines.exe"] {
        assert!(with("program", json!(program)).is_err(), "{program}");
    }
    for name in ["", "  ", "a\nb", "a\u{202e}b", "a\u{200b}", &"n".repeat(51)] {
        assert!(with("name", json!(name)).is_err(), "{name:?}");
        assert!(with("actions", json!([{"id": "a", "name": name}])).is_err(), "{name:?}");
    }
}

#[test]
fn it_brings_something_that_can_work() {
    let mut nothing = good();
    for field in ["actions", "columns", "viewers"] {
        nothing.as_object_mut().unwrap().remove(field);
    }
    assert!(read(&nothing).is_err());
    assert!(with("wants", json!([])).is_err(), "a column without names and files");
    assert!(with("wants", json!(["names"])).is_err(), "a viewer that cannot read");
    assert!(with("viewers", json!([{"id": "a", "endings": []}])).is_err(), "a viewer for everything");
    assert!(with("viewers", json!([{"id": "a", "endings": [".log"]}])).is_err());
    assert!(with("columns", json!([{"id": "a", "name": "A"}, {"id": "a", "name": "B"}])).is_err(), "twice the same id");
}

#[test]
fn an_action_is_only_for_what_it_says() {
    let mut action = read(&good()).unwrap().actions.remove(0);
    assert!(action.is_for([("a.txt", false), ("B.TXT", false)]));
    assert!(!action.is_for([("a.txt", false), ("b.png", false)]));
    assert!(!action.is_for([("folder.txt", true)]));
    assert!(!action.is_for([]));
    action.folders = true;
    assert!(action.is_for([("folder", true)]));
    action.endings.clear();
    assert!(action.is_for([("no ending", false)]));
    assert!(!action.is_for(std::iter::repeat_n(("a", false), MOST_ITEMS + 1)));
}

#[test]
fn an_update_that_wants_more_says_what() {
    let old = read(&good()).unwrap();
    let new = with("wants", json!(["read", "write", "names", "write"])).unwrap();
    assert_eq!(new.new_wants(Some(&old)), [Want::Write]);
    assert_eq!(old.new_wants(Some(&new)), []);
    assert_eq!(new.new_wants(None), [Want::Names, Want::Read, Want::Write]);
}

#[test]
fn switching_off_on_and_away() {
    let mut settings = Settings::default();
    settings.add_extension(read(&good()).unwrap());
    assert_eq!(settings.extensions_on().count(), 1);
    settings.stop_extension("example.lines", Trouble::Slow);
    assert_eq!(settings.extensions[0].trouble, Some(Trouble::Slow));
    assert_eq!(settings.extensions_on().count(), 0);
    settings.use_extension("example.lines", true);
    assert_eq!(settings.extensions[0].trouble, None);
    settings.add_extension(with("version", json!("2.0")).unwrap());
    assert_eq!(settings.extensions.len(), 1);
    assert_eq!(settings.extensions[0].manifest.version, "2.0");
    settings.remove_extension("example.lines");
    assert!(settings.extensions.is_empty());
}

#[test]
fn one_that_cannot_be_read_does_not_break_the_settings() {
    let mut newer = good();
    newer["wants"] = json!(["network"]);
    let text = json!({"show_hidden": true, "extensions": [{"manifest": newer}, {"manifest": good()}, 7]});
    let settings: Settings = serde_json::from_value(text).unwrap();
    assert!(settings.show_hidden);
    assert_eq!(settings.extensions.len(), 1);
    // One that was changed by hand to something bad stays off.
    let mut bad = good();
    bad["version"] = json!("..");
    let settings: Settings = serde_json::from_value(json!({"extensions": [{"manifest": bad}]})).unwrap();
    assert_eq!(settings.extensions_on().count(), 0);
}
