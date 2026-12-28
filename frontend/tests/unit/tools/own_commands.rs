//! The page with the user's own commands, and running one, in a window with real files.

use std::fs;

use backend_core::{
    actions::{
        ActionId,
        own::{ITEM, OwnCommand},
    },
    navigation::Place,
};
use gpui::{Entity, TestAppContext, VisualTestContext};
use gpui_component::input::InputState;

use crate::{
    app::{Backend, Command},
    window::tests::{go, messages, run, start, until},
};

fn set(input: &Entity<InputState>, text: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| input.update(cx, |input, cx| input.set_value(text.to_owned(), window, cx)));
}

fn saved(cx: &mut VisualTestContext) -> Vec<OwnCommand> {
    cx.update(|_, cx| Backend::engine(cx).settings.read(|settings| settings.own_commands.clone()))
}

#[gpui::test]
fn a_command_is_saved_only_when_it_can_work(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    run(&view, Command::Action(ActionId::EditCommands), cx);
    let page = view.read_with(cx, |view, _| view.own_commands().unwrap());
    let inputs = page.read_with(cx, |page, _| {
        let card = &page.cards[0];
        [card.name.clone(), card.program.clone(), card.arguments.clone()]
    });
    // The keyboard is in the first box of an empty page.
    cx.simulate_input("Mine");
    assert_eq!(inputs[0].read_with(cx, |input, _| input.value().to_string()), "Mine");
    assert!(!cx.update(|_, cx| page.read(cx).can_save(cx)));
    set(&inputs[1], "cmd", cx);
    cx.update(|window, cx| page.update(cx, |page, cx| page.add_mark(0, ITEM, window, cx)));
    // The names of files would become a part of the command line.
    assert!(!cx.update(|_, cx| page.read(cx).can_save(cx)));
    set(&inputs[1], "tool", cx);
    set(&inputs[2], "--in=", cx);
    cx.update(|window, cx| {
        page.update(cx, |page, cx| {
            page.add_mark(0, ITEM, window, cx);
            // One that stays empty is not saved.
            page.add(OwnCommand::default(), window, cx);
            page.save(window, cx);
        });
    });
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.own_commands().is_none()));
    let mine = OwnCommand { name: "Mine".into(), program: "tool".into(), arguments: "--in={item}".into() };
    assert_eq!(saved(cx), [mine]);
}

#[gpui::test]
fn a_command_runs_on_what_is_selected(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    fs::write(inside.join("a.txt"), "text").unwrap();
    let script = folder.0.join("own.cmd");
    fs::write(&script, "@echo off\r\necho %~n1> \"%~dp0heard.txt\"\r\n").unwrap();
    let program = script.to_string_lossy().into_owned();
    let command = OwnCommand { name: "Mine".into(), program, arguments: "{items}".into() };
    // On Home there is no folder, so it says so.
    run(&view, Command::RunOwn(command.clone()), cx);
    assert_eq!(messages(cx), 1);
    go(&view, &inside, cx);
    let heard = folder.0.join("heard.txt");
    until(cx, |cx| {
        cx.simulate_keystrokes("ctrl-a");
        run(&view, Command::RunOwn(command.clone()), cx);
        fs::read_to_string(&heard).is_ok_and(|text| text.trim_end() == "a")
    });
}

#[gpui::test]
fn the_list_of_files_lands_in_the_folder(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    fs::write(inside.join("a.txt"), "text").unwrap();
    fs::write(inside.join("=b.txt"), "text").unwrap();
    go(&view, &inside, cx);
    let list = inside.join("in.csv");
    until(cx, |cx| {
        if !list.exists() {
            run(&view, Command::Action(ActionId::SaveListAsCsv), cx);
        }
        fs::read_to_string(&list).is_ok_and(|text| text.lines().count() == 3)
    });
    let text = fs::read_to_string(&list).unwrap();
    assert!(text.contains("\"'=b.txt\",") && text.contains("\na.txt,"), "{text}");
}
