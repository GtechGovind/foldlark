use std::{fs, path::Path};

use backend_core::items::SavedSelection;
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};

use super::super::tests::{go, spoken, start, until};
use super::*;

/// Selects one file of the open folder and waits until the panel has looked inside.
fn select(view: &Entity<MainWindow>, name: &str, cx: &mut VisualTestContext) {
    until(cx, |cx| {
        cx.update(|_, cx| {
            let folder = view.read(cx).active_pane().and_then(|pane| pane.shown_folder()).cloned();
            folder.is_some_and(|folder| {
                folder.update(cx, |folder, cx| folder.select_name(name.into(), false, cx));
                folder.read(cx).only_selected().is_some_and(|(_, item)| item.name == name)
            })
        })
    });
    until(cx, |cx| {
        view.read_with(cx, |view, _| view.details.of.is_some() && !matches!(view.details.inside, Inside::Reading))
    });
}

/// A picture of one colour.
fn bmp(width: u32, height: u32) -> Vec<u8> {
    let row = (width * 3).next_multiple_of(4);
    let mut file = b"BM".to_vec();
    for number in [54 + row * height, 0, 54, 40, width, height, 1 | 24 << 16, 0, row * height, 0, 0, 0, 0] {
        file.extend(number.to_le_bytes());
    }
    file.extend(vec![90; (row * height) as usize]);
    file
}

fn facts(cx: &mut VisualTestContext) -> String {
    let nodes = spoken(cx);
    let named = nodes.iter().filter_map(|node| node["label"].as_str());
    named.filter(|label| label.contains(", Type ") || label.contains(", Items ")).collect::<Vec<_>>().join("|")
}

fn hide_from_reading(path: &Path) {
    // What a file that is only in the cloud looks like.
    let done = std::process::Command::new("attrib").arg("+O").arg(path).status().unwrap();
    assert!(done.success());
}

#[gpui::test]
fn the_panel_shows_what_is_inside_and_the_facts(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    cx.simulate_resize(size(px(1440.), px(900.)));
    let one = folder.make("one");
    fs::write(one.join("notes.md"), "# Brand voice\n\nWarm and short.\n").unwrap();
    fs::write(one.join("photo.bmp"), bmp(300, 200)).unwrap();
    fs::write(one.join("cloud.txt"), "far away").unwrap();
    hide_from_reading(&one.join("cloud.txt"));
    go(&view, &one, cx);
    until(cx, |cx| facts(cx).contains("one, Items 3"));

    select(&view, "notes.md", cx);
    view.read_with(cx, |view, _| {
        let Inside::Text(title, rows) = &view.details.inside else { panic!("no page") };
        assert_eq!((title.as_deref(), rows.as_ref()), (Some("Brand voice"), "Warm and short."));
    });
    let has = |label: &str, cx: &mut VisualTestContext| spoken(cx).iter().any(|node| node["label"] == label);
    assert!(facts(cx).contains("notes.md, Type") && has("Preview", cx));

    select(&view, "photo.bmp", cx);
    until(cx, |cx| facts(cx).contains("Pixels 300 x 200"));
    assert!(view.read_with(cx, |view, _| matches!(view.details.inside, Inside::Image(_))));

    // Reading it would download it.
    select(&view, "cloud.txt", cx);
    view.read_with(cx, |view, _| {
        assert!(matches!(view.details.inside, Inside::Closed) && view.details.jobs.is_empty());
    });

    // Without the panel nothing is kept.
    select(&view, "photo.bmp", cx);
    cx.simulate_resize(size(px(900.), px(700.)));
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.details.of.is_none() && matches!(view.details.inside, Inside::Reading)));
    assert_eq!(facts(cx), "");
    // Two folders need its room.
    cx.simulate_resize(size(px(1440.), px(900.)));
    until(cx, |cx| facts(cx).contains("photo.bmp"));
    cx.simulate_keystrokes("ctrl-shift-p");
    assert_eq!(facts(cx), "");
}

#[gpui::test]
fn the_panel_counts_several_and_only_a_short_first_line_is_a_title(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    cx.simulate_resize(size(px(1440.), px(900.)));
    let one = folder.0.join("one");
    let long = "A first line that goes on for much longer than a page is wide.";
    fs::write(one.join("a.txt"), long).unwrap();
    fs::write(one.join("b.rs"), "fn main() {}\nend").unwrap();
    until(cx, |cx| facts(cx).contains("Items 2"));
    for name in ["a.txt", "b.rs"] {
        select(&view, name, cx);
        assert!(view.read_with(cx, |view, _| matches!(view.details.inside, Inside::Text(None, _))), "{name}");
    }
    cx.simulate_keystrokes("ctrl-a");
    assert!(spoken(cx).iter().any(|node| node["label"] == "2 selected, Size 78 bytes"));
}

#[gpui::test]
fn a_position_kept_from_before_opens_with_its_details(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    cx.simulate_resize(size(px(1440.), px(900.)));
    let one = folder.make("one");
    fs::write(one.join("a.txt"), "text").unwrap();
    go(&view, &one, cx);
    select(&view, "a.txt", cx);
    let kept: Option<(f32, SavedSelection)> = view.read_with(cx, |view, cx| view.active_pane().unwrap().position(cx));
    assert!(kept.is_some());
    cx.simulate_keystrokes("alt-left");
    assert!(view.read_with(cx, |view, _| view.details.of.is_none()));
    cx.simulate_keystrokes("alt-right");
    until(cx, |cx| facts(cx).contains("a.txt"));
}
