use gpui::TestAppContext;

use super::*;
use crate::files::tests::{Test, TestFolder, item, named, names, rows};
use backend_core::{actions::ActionId, navigation::Place};
use backend_engine::files::FolderEvent;

const LONG: &str = "Minutes of the meeting about the new building in the old town, second version.docx";

fn measured<T>(cx: &mut TestAppContext, with: impl FnOnce(&Measure) -> T) -> T {
    cx.update(|cx| with(&Measure::new(13., cx)))
}

#[gpui::test]
fn a_long_name_keeps_its_start_and_its_ending(cx: &mut TestAppContext) {
    measured(cx, |measure| {
        for lines in 1..=3 {
            let short = measure.without_middle(LONG, 130., lines).unwrap();
            assert!(measure.lines(&short, 130.) <= lines, "{short}");
            let (start, end) = short.split_once(ELLIPSIS).unwrap();
            assert!(LONG.starts_with(start) && LONG.ends_with(end) && end.ends_with(".docx"), "{short}");
        }
        assert_eq!(measure.without_middle("short.txt", 130., 1), None);
        assert!(measure.is_cut(LONG, 130.) && !measure.is_cut("short.txt", 130.));
        assert!(!measure.is_cut(LONG, measure.width(LONG)) && measure.is_cut(LONG, measure.width(LONG) - 2.));
    });
}

#[gpui::test]
fn no_sign_of_several_parts_is_cut_apart(cx: &mut TestAppContext) {
    // A family, a flag, and an e whose accent is a letter of its own.
    let parts = ["👨‍👩‍👧‍👦", "🇮🇳", "e\u{301}"];
    let name = parts.iter().cycle().take(90).copied().collect::<String>();
    measured(cx, |measure| {
        for width in 20..160 {
            for lines in 1..=3 {
                let Some(short) = measure.without_middle(&name, width as f32, lines) else { continue };
                let (start, end) = short.split_once(ELLIPSIS).unwrap();
                for mut side in [start, end] {
                    while !side.is_empty() {
                        let part = parts.iter().find(|part| side.starts_with(**part));
                        side = &side[part.unwrap_or_else(|| panic!("{width}: {side}")).len()..];
                    }
                }
            }
        }
    });
}

#[gpui::test]
fn icons_leave_room_for_the_longest_name_and_no_more(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt", "b.txt"]), cx);
    test.act(ActionId::ViewIcons);
    let sizes = |test: &mut Test| test.view.read_with(test.cx, |view, _| (view.name_lines, view.row_step()));
    let (lines, low) = sizes(&mut test);
    assert_eq!(lines, 1);
    test.send(FolderEvent::Rows(named(&["a.txt", LONG])));
    let (lines, high) = sizes(&mut test);
    assert!(lines == 3 && high > low + 20., "{lines} {low} {high}");
    test.act(ActionId::ViewDetails);
    assert_eq!(sizes(&mut test).0, 1);
}

#[gpui::test]
fn files_and_folders_can_be_mixed_by_date(cx: &mut TestAppContext) {
    let folder = TestFolder::new(&["old.txt", "new.txt"]);
    std::fs::create_dir(folder.0.join("middle")).unwrap();
    let time = |name: &str, seconds| {
        use std::os::windows::fs::OpenOptionsExt;
        // Lets a folder be opened too.
        let file = std::fs::OpenOptions::new().write(true).custom_flags(0x0200_0000).open(folder.0.join(name)).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds)).unwrap();
    };
    for (name, at) in [("old.txt", 1_000_000_000), ("middle", 1_100_000_000), ("new.txt", 1_200_000_000)] {
        time(name, at);
    }
    let mut test = Test::at(Place::Folder(folder.0.clone()), cx);
    test.until("rows", |view| view.rows.visible.len() == 3 && !view.rows.is_loading);
    test.act(ActionId::SortByDate);
    test.until("folders first", |view| names(view) == ["middle", "new.txt", "old.txt"]);
    test.act(ActionId::FoldersFirst);
    test.until("mixed", |view| names(view) == ["new.txt", "middle", "old.txt"]);
}

#[gpui::test]
fn a_column_fits_its_longest_text(cx: &mut TestAppContext) {
    let mut test = Test::with(rows(vec![item("a.txt"), item("b.averyveryverylongending"), item("c")]), cx);
    let widths = |test: &mut Test| {
        test.view.read_with(test.cx, |view, _| {
            let width = |id| view.column_width(&id).unwrap();
            (width(ColumnId::Type), width(ColumnId::Date), width(ColumnId::Size))
        })
    };
    let before = widths(&mut test);
    // The edge beside the size is only for the size.
    let edge = test.view.read_with(test.cx, |view, _| {
        let right = view.width - view.edge() - crate::files::sizes::SIDE;
        gpui::point(px(right - view.column_width(&ColumnId::Size).unwrap() - 7.), px(14.))
    });
    let double = |test: &mut Test, at| {
        for count in 1..=2 {
            let (button, modifiers) = (gpui::MouseButton::Left, gpui::Modifiers::none());
            test.cx.simulate_event(gpui::MouseDownEvent {
                position: at,
                button,
                modifiers,
                click_count: count,
                first_mouse: false,
            });
            test.cx.simulate_event(gpui::MouseUpEvent { position: at, button, modifiers, click_count: count });
        }
        test.cx.run_until_parked();
    };
    double(&mut test, edge);
    let (kind, date, size) = widths(&mut test);
    assert!((kind, date) == (before.0, before.1) && size != before.2, "{before:?} {size}");
    // The one beside the names fits all.
    test.act(ActionId::FitColumns);
    let all = widths(&mut test);
    assert!(all.0 > before.0 && all.1 != before.1, "{before:?} {all:?}");
    let sorted = test.view.read_with(test.cx, |view, _| view.look.order.by);
    assert_eq!(sorted, SortBy::Name, "the clicks were not for the column name");
}

#[test]
fn only_the_longest_texts_are_kept() {
    let texts = (0..1000).map(|number| "x".repeat(number % 50));
    let found = longest(texts);
    assert_eq!((found.len(), found[0].len(), found[23].len()), (LONGEST, 49, 26));
}
