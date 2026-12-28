//! The page where people add their own commands for the menu and Ctrl K.

use backend_core::actions::own::{CommandProblem, FOLDER, ITEM, ITEMS, OwnCommand};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, PathPromptOptions, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder, px,
};
use gpui_component::{
    Disableable,
    input::{Input, InputEvent, InputState},
};

use super::{
    cover::on_escape,
    page::{head, text_box},
};
use crate::{
    app::{self, Backend, Command, Run},
    ui::{
        controls::{component_icon, icon_button, text_button},
        text::{t, t_with},
        theme::{colors, letters},
    },
};

/// What the buttons below the arguments put in.
const MARKS: [(&str, &str); 3] =
    [("tools.own.items", ITEMS), ("tools.own.each_item", ITEM), ("tools.own.folder", FOLDER)];

pub struct OwnCommands {
    run: Run,
    focus: FocusHandle,
    pub(super) cards: Vec<Card>,
    next_id: usize,
    _escape: Subscription,
}

pub(super) struct Card {
    id: usize,
    pub name: Entity<InputState>,
    pub program: Entity<InputState>,
    pub arguments: Entity<InputState>,
    _events: [Subscription; 3],
}

impl Card {
    fn command(&self, cx: &App) -> OwnCommand {
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        OwnCommand { name: text(&self.name), program: text(&self.program), arguments: text(&self.arguments) }
    }
}

impl OwnCommands {
    pub fn new(run: Run, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let escape = on_escape(&focus, cx, |page, window, cx| (page.run)(Command::CloseCover, window, cx));
        let mut page = Self { run, focus, cards: Vec::new(), next_id: 0, _escape: escape };
        let commands = Backend::engine(cx).settings.read(|settings| settings.own_commands.clone());
        commands.into_iter().for_each(|command| page.add(command, window, cx));
        if page.cards.is_empty() {
            page.add(OwnCommand::default(), window, cx);
        }
        page
    }

    /// Ready to type when there is nothing yet.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        match self.cards.as_slice() {
            [only] if only.command(cx) == OwnCommand::default() => {
                only.name.read(cx).focus_handle(cx).focus(window, cx);
            }
            _ => self.focus.focus(window, cx),
        }
    }

    pub(super) fn add(&mut self, command: OwnCommand, window: &mut Window, cx: &mut Context<Self>) {
        let mut input = |label, text: String| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(t(label)).default_value(text));
            let events = cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
            (input, events)
        };
        let (name, names) = input("tools.own.name", command.name);
        let (program, programs) = input("tools.own.program", command.program);
        let (arguments, all) = input("tools.own.arguments", command.arguments);
        self.cards.push(Card { id: self.next_id, name, program, arguments, _events: [names, programs, all] });
        self.next_id += 1;
        cx.notify();
    }

    /// The commands that are filled in. The empty ones are left out.
    fn commands(&self, cx: &App) -> Vec<OwnCommand> {
        let commands = self.cards.iter().map(|card| card.command(cx));
        commands.filter(|command| *command != OwnCommand::default()).collect()
    }

    pub(super) fn can_save(&self, cx: &App) -> bool {
        let commands = self.commands(cx);
        commands.iter().all(|command| command.problem().is_none())
            && Backend::engine(cx).settings.read(|settings| settings.own_commands != commands)
    }

    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_save(cx) {
            let commands = self.commands(cx);
            app::change_settings(move |settings| settings.own_commands = commands, cx);
            (self.run)(Command::CloseCover, window, cx);
        }
    }

    fn remove(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.cards.retain(|card| card.id != id);
        // The button that had the keyboard is gone.
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Puts a mark behind the arguments, as a word of its own unless something like `--in=` waits for it.
    pub(super) fn add_mark(&mut self, id: usize, mark: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = self.cards.iter().find(|card| card.id == id) else { return };
        card.arguments.update(cx, |input, cx| {
            let text = input.value();
            let between = if text.is_empty() || text.ends_with([' ', '=', '"']) { "" } else { " " };
            input.set_value(format!("{text}{between}{mark}"), window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    /// Lets the user choose a program in the window of Windows.
    fn choose(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |page, cx| {
            // Nothing chosen, or the window of Windows did not open.
            let Ok(Ok(Some(mut paths))) = chosen.await else { return };
            let Some(path) = paths.pop() else { return };
            let _ = page.update_in(cx, |page, window, cx| {
                let Some(card) = page.cards.iter().find(|card| card.id == id) else { return };
                let set = |input: &Entity<InputState>, text: String, window: &mut Window, cx: &mut App| {
                    input.update(cx, |input, cx| input.set_value(text, window, cx));
                };
                set(&card.program, path.to_string_lossy().into_owned(), window, cx);
                if card.name.read(cx).value().trim().is_empty() {
                    let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    set(&card.name, name, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn card(&self, card: &Card, cx: &mut Context<Self>) -> AnyElement {
        let (id, command) = (card.id, card.command(cx));
        let problem = command.problem().filter(|_| command != OwnCommand::default());
        let input = |input: &Entity<InputState>, label, cx: &App| text_box(Input::new(input).aria_label(t(label)), cx);
        let row = || div().flex().flex_none().items_center().gap(px(10.));
        let named = if command.name.is_empty() { t("tools.own.new").to_owned() } else { command.name };
        let choose = icon_button(("own-choose", id), "folder-open", t("tools.own.choose"))
            .on_click(cx.listener(move |page, _, window, cx| page.choose(id, window, cx)));
        let remove = icon_button(("own-remove", id), "trash", t_with("tools.own.remove", &named))
            .on_click(cx.listener(move |page, _, window, cx| page.remove(id, window, cx)));
        let marks = MARKS.into_iter().enumerate().map(|(at, (label, mark))| {
            text_button(("own-mark", id * MARKS.len() + at), t(label), false, cx)
                .icon(component_icon("plus"))
                .on_click(cx.listener(move |page, _, window, cx| page.add_mark(id, mark, window, cx)))
        });
        let marks: Vec<_> = marks.collect();
        div()
            .id(("own-command", id))
            .role(Role::Group)
            .aria_label(named)
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(14.))
            .max_w(px(760.))
            .rounded(px(14.))
            .bg(colors(cx).background)
            .child(row().child(input(&card.name, "tools.own.name", cx)).child(remove))
            .child(row().child(input(&card.program, "tools.own.program", cx)).child(choose))
            .child(row().child(input(&card.arguments, "tools.own.arguments", cx)))
            .child(row().flex_wrap().children(marks))
            .when_some(problem, |card, problem| {
                let text = t(problem_key(problem));
                let note = div().id("own-problem").role(Role::Alert).aria_label(text);
                card.child(note.text_size(letters(12.5, cx)).text_color(colors(cx).danger).child(text))
            })
            .into_any_element()
    }
}

impl Render for OwnCommands {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let save = text_button("own-save", t("tools.own.save"), true, cx)
            .disabled(!self.can_save(cx))
            .on_click(cx.listener(|page, _, window, cx| page.save(window, cx)));
        let close = icon_button("tool-close", "close", t("tools.close"))
            .on_click(cx.listener(|page, _, window, cx| (page.run)(Command::CloseCover, window, cx)));
        let add = text_button("own-add", t("tools.own.add"), false, cx).icon(component_icon("plus")).on_click(
            cx.listener(|page, _, window, cx| {
                page.add(OwnCommand::default(), window, cx);
                if let Some(card) = page.cards.last() {
                    card.name.read(cx).focus_handle(cx).focus(window, cx);
                }
            }),
        );
        let cards: Vec<_> = self.cards.iter().map(|card| self.card(card, cx)).collect();
        div()
            .id("own-commands")
            .role(Role::Main)
            .aria_label(t("tools.own"))
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .text_color(colors(cx).text)
            .child(head(t("tools.own"), None, vec![save.into_any_element(), close.into_any_element()], cx))
            .child(
                div()
                    .id("own-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .px(px(24.))
                    .pb(px(18.))
                    .children(cards)
                    .child(div().flex().flex_none().child(add)),
            )
    }
}

fn problem_key(problem: CommandProblem) -> &'static str {
    match problem {
        CommandProblem::NoName => "tools.own.problem.no_name",
        CommandProblem::NoProgram => "tools.own.problem.no_program",
        CommandProblem::OpenQuote => "tools.own.problem.open_quote",
        CommandProblem::ItemsNotAlone => "tools.own.problem.items_not_alone",
        CommandProblem::WouldRunNames => "tools.own.problem.would_run_names",
    }
}
