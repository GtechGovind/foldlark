use super::*;
use crate::store::tests::{TempFolder, helper_folder, run_and_kill, set_read_only};
use std::{fs, time::Duration};

fn names(folder: &TempFolder) -> Vec<String> {
    let mut names: Vec<_> =
        fs::read_dir(&folder.0).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn a_missing_file_gives_defaults_and_a_change_makes_it_readable() {
    let folder = TempFolder::new();
    let path = folder.0.join("inside").join("settings.json");
    let (mut file, problem) = SettingsFile::open(&path);
    assert_eq!((file.settings(), problem), (&Settings::default(), None));
    file.change(|settings| settings.theme = Theme::Dark).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(
        text.starts_with("{\n  \"theme\": \"dark\",\n  \"show_hidden\": false,\n") && text.ends_with("\n}\n"),
        "{text}"
    );
    assert_eq!(SettingsFile::open(&path).0.settings().theme, Theme::Dark);
}

#[test]
fn an_edit_by_hand_is_taken_over_and_never_lost() {
    let folder = TempFolder::new();
    let path = folder.0.join("settings.json");
    let (mut file, _) = SettingsFile::open(&path);
    file.change(|settings| settings.theme = Theme::Dark).unwrap();
    assert_eq!(file.reload(), Ok(false), "our own save is not an edit");

    fs::write(&path, "\u{FEFF}{ \"show_hidden\": true, \"theme\": \"light\" }").unwrap();
    assert_eq!(file.reload(), Ok(true));
    assert_eq!((file.settings().theme, file.settings().show_hidden), (Theme::Light, true));

    // Edited again, and the app saves before it has noticed.
    fs::write(&path, "{ \"show_hidden\": false, \"theme\": \"light\" }").unwrap();
    file.change(|settings| settings.theme = Theme::Dark).unwrap();
    let (file, _) = SettingsFile::open(&path);
    assert_eq!((file.settings().theme, file.settings().show_hidden), (Theme::Dark, false));
}

#[test]
fn unknown_fields_are_kept() {
    let folder = TempFolder::new();
    let path = folder.0.join("settings.json");
    fs::write(&path, r#"{ "from_the_future": { "a": [1, 2.5] }, "show_hidden": true }"#).unwrap();
    let (mut file, problem) = SettingsFile::open(&path);
    assert_eq!(problem, None);
    file.change(|settings| settings.theme = Theme::Light).unwrap();
    let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["from_the_future"]["a"], serde_json::json!([1, 2.5]));
    assert_eq!(saved["show_hidden"], true);
}

#[test]
fn what_a_newer_version_saved_costs_no_other_setting() {
    let folder = TempFolder::new();
    let path = folder.0.join("settings.json");
    let newer = r#"{ "show_hidden": true, "rename_presets": [
        { "name": "new", "rules": { "steps": [{ "do": "translate", "to": "de" }] } },
        { "name": "old", "rules": { "steps": [{ "do": "capitals", "style": "small" }] } },
        "not even a preset" ] }"#;
    fs::write(&path, newer).unwrap();
    let (file, problem) = SettingsFile::open(&path);
    assert_eq!((problem, file.settings().show_hidden), (None, true));
    // Without the step it does not know, a preset would make other names than the user wants.
    let names: Vec<_> = file.settings().rename_presets.iter().map(|preset| preset.name.as_str()).collect();
    assert_eq!(names, ["old"]);
}

#[test]
fn choices_are_plain_words_in_the_file() {
    let folder = TempFolder::new();
    let path = folder.0.join("settings.json");
    let words = r#"{ "new_tab": "same_folder", "from_outside": "window", "same_name": "keep_both",
        "typing": "filter", "start_in": "downloads", "terminal": "command_prompt", "search_in": "folder" }"#;
    fs::write(&path, words).unwrap();
    let (file, problem) = SettingsFile::open(&path);
    let expected = Settings {
        new_tab: NewTab::SameFolder,
        from_outside: OpensIn::Window,
        same_name: SameName::KeepBoth,
        typing: Typing::Filter,
        start_in: StartIn::Downloads,
        terminal: Terminal::CommandPrompt,
        search_in: SearchIn::Folder,
        ..Settings::default()
    };
    assert_eq!((file.settings(), problem), (&expected, None));
}

#[test]
fn a_broken_file_is_kept_as_a_copy_and_reported() {
    let folder = TempFolder::new();
    let path = folder.0.join("settings.json");
    for broken in ["{ \"theme\": ", "", "[1, 2]"] {
        fs::write(&path, broken).unwrap();
        let (file, problem) = SettingsFile::open(&path);
        assert_eq!((file.settings(), problem), (&Settings::default(), Some(SettingsError::Broken)));
    }
    assert_eq!(names(&folder), ["settings.json.broken-1", "settings.json.broken-2", "settings.json.broken-3"]);
    assert_eq!(fs::read_to_string(folder.0.join("settings.json.broken-1")).unwrap(), "{ \"theme\": ");
}

#[test]
fn one_wrong_value_does_not_cost_the_others() {
    let folder = TempFolder::new();
    let path = folder.0.join("settings.json");
    let text = r#"{ "accent": "pink", "corners": -4, "text_size": 17, "toolbar": [1], "theme": "dark", "new": 1,
        "keys": { "pin": "ctrl+q" }, "window": {}, "recent_files": 70000, "home_order": ["recent"], "blur": null }"#;
    fs::write(&path, text).unwrap();
    let (mut file, problem) = SettingsFile::open(&path);
    assert_eq!(problem, Some(SettingsError::PartlyBroken));
    let mut expected =
        Settings { theme: Theme::Dark, text_size: 17, home_order: vec!["recent".into()], ..Settings::default() };
    expected.other.insert("new".into(), 1.into());
    assert_eq!(file.settings(), &expected);
    assert_eq!(fs::read_to_string(folder.0.join("settings.json.broken-1")).unwrap(), text, "nothing is lost");
    file.change(|_| {}).unwrap();
    assert_eq!(SettingsFile::open(&path).1, None);
}

#[test]
fn a_broken_edit_while_running_keeps_the_settings_in_use() {
    let folder = TempFolder::new();
    let path = folder.0.join("settings.json");
    let (mut file, _) = SettingsFile::open(&path);
    file.change(|settings| settings.theme = Theme::Dark).unwrap();
    fs::write(&path, "{ oops").unwrap();
    assert_eq!(file.reload(), Err(SettingsError::Broken));
    assert_eq!(file.settings().theme, Theme::Dark);
    let result = file.change(|settings| settings.show_hidden = true);
    assert_eq!(result, Err(SettingsError::Broken), "the user hears that the edit was put aside");
    assert_eq!(names(&folder), ["settings.json", "settings.json.broken-1"]);
    let (file, _) = SettingsFile::open(&path);
    assert_eq!((file.settings().theme, file.settings().show_hidden), (Theme::Dark, true));
}

#[test]
fn a_file_that_cannot_be_written_keeps_the_change_in_memory() {
    let folder = TempFolder::new();
    let path = folder.0.join("settings.json");
    let (mut file, _) = SettingsFile::open(&path);
    file.change(|_| {}).unwrap();
    set_read_only(&path, true);
    let result = file.change(|settings| settings.theme = Theme::Dark);
    set_read_only(&path, false);
    assert_eq!(result, Err(SettingsError::ReadOnly));
    assert_eq!(file.settings().theme, Theme::Dark);
    assert_eq!(file.reload(), Ok(false), "the old file must not undo the change");
    file.change(|_| {}).unwrap();
    assert_eq!(SettingsFile::open(&path).0.settings().theme, Theme::Dark);
}

#[test]
fn a_kill_while_saving_leaves_the_old_or_the_new_file() {
    let folder = TempFolder::new();
    for round in 0..5 {
        run_and_kill("settings::tests::helper_saves_all_the_time", &folder.0, Duration::from_millis(20 + round * 13));
        let (file, problem) = SettingsFile::open(&folder.0.join("settings.json"));
        assert_eq!(problem, None);
        assert_eq!(file.settings().other["filler"].as_str().unwrap().len(), 100_000);
    }
}

#[test]
#[ignore = "started by the test above"]
fn helper_saves_all_the_time() {
    let Some(folder) = helper_folder() else { return };
    let (mut file, _) = SettingsFile::open(&folder.join("settings.json"));
    for letter in ["a", "b"].into_iter().cycle() {
        file.change(|settings| drop(settings.other.insert("filler".into(), letter.repeat(100_000).into()))).unwrap();
        // The parent only waits for this file to exist.
        fs::write(folder.join("ready"), "").unwrap();
    }
}

#[test]
fn trouble_with_an_add_on_is_kept_until_the_user_turns_it_on_again() {
    let mut settings = Settings::default();
    settings.note_trouble("a", "One", Trouble::Slow);
    settings.note_trouble("b", "Two", Trouble::Crashed);
    let states = |settings: &Settings| -> Vec<_> {
        settings.add_ons.iter().map(|add_on| (add_on.name.clone(), add_on.trouble, add_on.is_off)).collect()
    };
    let (slow, crashed) = (Some(Trouble::Slow), Some(Trouble::Crashed));
    assert_eq!(states(&settings), [("One".into(), slow, false), ("Two".into(), crashed, true)]);
    settings.note_trouble("a", "One", Trouble::Crashed);
    settings.use_add_on("b", true);
    assert_eq!(states(&settings), [("One".into(), crashed, true)]);
    settings.note_trouble("a", "One", Trouble::Slow);
    assert_eq!(states(&settings), [("One".into(), slow, true)], "slow must not turn it on");
    settings.use_add_on("a", true);
    settings.note_trouble("a", "One", Trouble::Slow);
    settings.use_add_on("a", false);
    assert_eq!(states(&settings), [("One".into(), slow, true)]);
    let text = serde_json::to_string(&settings).unwrap();
    assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), settings);
}

#[test]
fn windows_languages_choose_ours() {
    let best = |names: &[&str]| Language::best_of(&names.iter().map(ToString::to_string).collect::<Vec<_>>());
    assert_eq!(best(&["de-AT", "en-US"]), Language::German);
    assert_eq!(best(&["fr-FR", "en-GB", "de-DE"]), Language::English);
    assert_eq!(best(&["hi-IN"]), Language::English);
    assert_eq!(best(&[]), Language::English);
}
