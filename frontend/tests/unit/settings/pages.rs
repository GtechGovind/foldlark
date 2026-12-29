//! The lists of settings, without a window.

use std::collections::BTreeMap;

use super::{
    super::{
        controls::ACCENTS,
        options::{Part, Pick, Words},
    },
    *,
};

fn all() -> impl Iterator<Item = &'static options::Setting> {
    PAGES.iter().flat_map(|page| page.columns).flatten().flat_map(|group| group.rows)
}

/// The names of the fields that differ.
fn changed(one: &Settings, other: &Settings) -> Vec<String> {
    let fields = |settings: &Settings| match serde_json::to_value(settings) {
        Ok(serde_json::Value::Object(fields)) => fields,
        other => panic!("{other:?}"),
    };
    let other = fields(other);
    fields(one).into_iter().filter(|(name, value)| other[name] != *value).map(|(name, _)| name).collect()
}

fn check_picks(label: &str, picks: &[Pick], of: &mut BTreeMap<String, Vec<String>>) {
    let start = Settings::default();
    assert_eq!(picks.iter().filter(|pick| (pick.is_chosen)(&start)).count(), 1, "{label}");
    for (number, pick) in picks.iter().enumerate() {
        let mut new = start.clone();
        (pick.choose)(&mut new);
        let chosen: Vec<_> = (0..picks.len()).filter(|other| (picks[*other].is_chosen)(&new)).collect();
        assert_eq!(chosen, [number], "{label}: {}", pick.label);
        of.entry(label.into()).or_default().extend(changed(&start, &new));
    }
}

#[test]
fn every_control_changes_the_field_it_names_and_no_other() {
    let start = Settings::default();
    let mut of = BTreeMap::<String, Vec<String>>::new();
    for setting in all() {
        match &setting.control {
            Control::Switch(read, write) => {
                let mut new = start.clone();
                write(&mut new, !read(&start));
                assert_ne!(read(&new), read(&start), "{}", setting.label);
                of.entry(setting.label.into()).or_default().extend(changed(&start, &new));
            }
            Control::Choice(picks) | Control::List(picks) => check_picks(setting.label, picks, &mut of),
            Control::Slider(range) => {
                let usual = (range.read)(&start);
                assert!((range.least..=range.most).contains(&usual), "{}", setting.label);
                for value in [range.least, range.most] {
                    let mut new = start.clone();
                    (range.write)(&mut new, value);
                    assert_eq!((range.read)(&new), value, "{}", setting.label);
                    of.entry(setting.label.into()).or_default().extend(changed(&start, &new));
                }
            }
            Control::Part(Part::Summon) => check_picks(setting.label, summon::KEYS, &mut of),
            Control::Part(Part::DailyLook) => {
                of.entry(setting.label.into()).or_default().push("look_for_updates".into())
            }
            Control::Accent => of.entry(setting.label.into()).or_default().push("accent".into()),
            Control::Part(_) => {}
        }
    }
    // Where the name of the text and the name of the field are not the same.
    let other_names = [
        ("settings.folders", "accent_folders"),
        ("settings.sort", "sort_by sort_descending"),
        ("settings.group", "group_by"),
        ("settings.open_as", "open_as"),
        ("settings.details", "show_details"),
        ("settings.free_space", "show_free_space"),
        ("settings.double_click_tab", "double_click_closes_tab"),
        ("settings.index.on", "index"),
        ("settings.text_index.on", "text_index"),
        ("settings.open_with", "one_click"),
        // The others of these are chosen in the list itself.
        ("settings.show_checksums", "columns"),
    ];
    let mut fields = Vec::new();
    for (label, mut names) in of {
        names.sort();
        names.dedup();
        let name = label.trim_start_matches("settings.");
        let expected = other_names.iter().find(|(other, _)| *other == label).map_or(name, |(_, name)| name);
        assert_eq!(names.join(" "), expected, "{label}");
        fields.extend(names);
    }
    // No other field is without a control. Drives, folders of text and both kinds of add-ons come from what is there,
    // rules for views are made in the menu of a folder, servers have a window of their own, the pages of `tools` keep
    // the rules of folders, own commands and saved renames, the window is moved, and the first screen is shown once.
    // The keys, the buttons, the editor and the parts of Home are lists that their page draws itself.
    let others = [
        "add_ons",
        "extensions",
        "folder_rules",
        "index_skips",
        "menus",
        "own_commands",
        "rename_presets",
        "servers",
        "text_index_folders",
        "view_rules",
        "welcomed",
        "window",
    ];
    let drawn = [
        "keys",
        "toolbar",
        "editor",
        "home_order",
        "theme_file",
        "shared_folder",
        "from_explorer",
        "not_on_taskbar",
        "home_continue",
        "home_apps",
        "home_recent",
        "home_together",
        "home_devices",
        "home_downloads",
        "home_drives",
        "photo_folders",
        "import_folder",
        "known_devices",
    ];
    fields.extend(others.into_iter().chain(drawn).map(String::from));
    let mut every: Vec<_> = serde_json::to_value(&start).unwrap().as_object().unwrap().keys().cloned().collect();
    every.sort();
    fields.sort();
    assert_eq!(fields, every);
}

#[test]
fn every_text_is_in_the_language_file() {
    let mut keys =
        vec!["settings.found_none", "settings.index.drive", "settings.problem.save", "settings.summon.taken"];
    keys.extend(["settings.add_on.slow", "settings.add_on.crashed", "settings.add_on.off", "settings.add_on.use"]);
    for page in PAGES {
        keys.push(page.title);
        keys.extend(page.columns.into_iter().flatten().map(|group| group.title));
    }
    for setting in all() {
        keys.push(setting.label);
        match &setting.control {
            Control::Choice(picks) | Control::List(picks) => keys.extend(picks.iter().map(|pick| pick.label)),
            Control::Part(Part::Summon) => keys.extend(summon::KEYS.iter().map(|pick| pick.label)),
            Control::Slider(Range { words: Words::Names(names), .. }) => keys.extend(*names),
            _ => {}
        }
    }
    for key in keys.into_iter().chain(ACCENTS.map(|(_, name)| name)).filter(|key| !key.is_empty()) {
        assert_ne!(t(key), key);
    }
}

#[test]
fn the_search_finds_settings_by_name_and_by_value() {
    let find = |wanted: &str| all().filter(|row| row.is_about(wanted)).map(|row| row.label).collect::<Vec<_>>();
    assert_eq!(find("recycle"), ["settings.use_recycle_bin", "settings.keys.files", "settings.keys.window"]);
    assert_eq!(find("two clicks"), ["settings.open_with"]);
    assert_eq!(find("newest"), ["settings.sort"]);
    assert!(find("background").contains(&"settings.keep_running"));
    assert!(find("no such thing").is_empty());
    assert_eq!(find("recent files"), ["settings.home_parts"]);
    // Keys are found by the name of their action.
    assert_eq!(find("invert"), ["settings.keys.files"]);
}

#[test]
fn values_read_well() {
    let say = |label: &str, value| {
        all().find_map(|row| match &row.control {
            Control::Slider(range) if row.label == label => Some(range.say(value)),
            _ => None,
        })
    };
    assert_eq!(say("settings.motion_speed", 100).unwrap(), "1.0x");
    assert_eq!(say("settings.text_size", 14).unwrap(), "14 px");
    assert_eq!(say("settings.shadow", 50).unwrap(), "50%");
    let blur = [0, 1, 2, 3].map(|value| say("settings.blur", value).unwrap());
    assert_eq!(blur, ["Off", "Low", "Medium", "High"]);
    let swipe = [60, 120, 180, 240].map(|value| say("settings.swipe_distance", value).unwrap());
    assert_eq!(swipe, ["Shortest", "Short", "Long", "Longest"]);
}
