//! The dialog that makes an archive: its name, kind, password and parts.

use backend_core::{
    items::{ItemKind, ItemPath},
    operations::names::{check_name, split_ending},
};
use backend_engine::archives::{Format, How, Level, Password};
use gpui::{
    App, AppContext, Context, Entity, IntoElement, Render, Role, SharedString, Subscription, Window, div, prelude::*,
    px,
};
use gpui_component::{
    WindowExt,
    input::{Input, InputEvent, InputState},
    scroll::ScrollableElement,
};

use crate::{
    app::{Command, FileWork, Run},
    ui::{
        controls::{choice, field, text_button},
        text::{number, t, t_with},
        theme::{colors, letters},
    },
};

const WIDTH: f32 = 560.;
const MB: u64 = 1 << 20;
/// For mail, chats, a CD, and the largest file of a FAT32 drive.
const PARTS: [(Option<u64>, &str); 5] = [
    (None, "tools.archive.parts.none"),
    (Some(25 * MB), "tools.archive.parts.25"),
    (Some(100 * MB), "tools.archive.parts.100"),
    (Some(700 * MB), "tools.archive.parts.700"),
    (Some(4095 * MB), "tools.archive.parts.4095"),
];

/// Asks how, and then makes an archive of `items` in `folder`. `kind` is that of the first one.
pub fn make_archive(
    items: Vec<ItemPath>,
    kind: ItemKind,
    folder: ItemPath,
    run: Run,
    window: &mut Window,
    cx: &mut App,
) {
    if items.is_empty() {
        return;
    }
    let form = cx.new(|cx| Form::new(items, kind, folder, run, window, cx));
    let name = form.read(cx).name.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        crate::transfers::sheet(dialog, WIDTH, 26., t("tools.archive"), form.clone(), cx)
            .centered()
            .overlay_closable(false)
            // Enter in a field makes the archive, and the form closes the dialog.
            .on_ok(|_, _, _| false)
    });
    name.update(cx, |name, cx| name.focus(window, cx));
}

pub struct Form {
    items: Vec<ItemPath>,
    folder: ItemPath,
    run: Run,
    pub name: Entity<InputState>,
    pub password: Entity<InputState>,
    pub format: Format,
    level: Level,
    part_size: Option<u64>,
    /// The name cannot be used, as a key of the language file.
    problem: Option<&'static str>,
    _events: [Subscription; 2],
}

impl Form {
    pub fn new(
        items: Vec<ItemPath>,
        kind: ItemKind,
        folder: ItemPath,
        run: Run,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let own = suggested(&items, kind, &folder);
        let name = cx.new(|cx| InputState::new(window, cx).default_value(own));
        name.update(cx, |name, cx| name.set_selected_range(0..name.value().len(), cx));
        let password =
            cx.new(|cx| InputState::new(window, cx).masked(true).placeholder(t("tools.archive.password.none")));
        let listen = |input: &Entity<InputState>, window: &mut Window, cx: &mut Context<Self>| {
            cx.subscribe_in(input, window, |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.problem = this.check(cx).err();
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.make(window, cx),
                _ => {}
            })
        };
        let events = [listen(&name, window, cx), listen(&password, window, cx)];
        Self {
            items,
            folder,
            run,
            name,
            password,
            format: Format::default(),
            level: Level::default(),
            part_size: None,
            problem: None,
            _events: events,
        }
    }

    /// The whole name of the archive, or what is wrong with it.
    fn check(&self, cx: &App) -> Result<String, &'static str> {
        let typed = self.name.read(cx).value();
        let typed = typed.trim();
        let ending = self.format.ending();
        // Someone may type the ending too.
        let own = match typed.len().checked_sub(ending.len()).and_then(|at| typed.split_at_checked(at)) {
            Some((own, end)) if end.eq_ignore_ascii_case(ending) => own,
            _ => typed,
        };
        if own.is_empty() {
            return Err("tools.archive.name.empty");
        }
        let name = format!("{own}{ending}");
        check_name(&name).map_err(|_| "tools.archive.name.bad")?;
        Ok(name)
    }

    pub fn make(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = match self.check(cx) {
            Ok(name) => name,
            Err(problem) => {
                self.problem = Some(problem);
                return cx.notify();
            }
        };
        let password = self.password.read(cx).value().to_string();
        let password = (self.format == Format::Zip && !password.is_empty()).then_some(Password(password));
        let how = How { format: self.format, level: self.level, password, part_size: self.part_size };
        let work = FileWork::Pack { items: self.items.clone(), to: self.folder.join(name), how };
        let run = self.run.clone();
        window.defer(cx, move |window, cx| {
            window.close_dialog(cx);
            run(Command::Work(work), window, cx);
        });
    }
}

/// The name of the one item, or of the folder that holds them all.
fn suggested(items: &[ItemPath], kind: ItemKind, folder: &ItemPath) -> String {
    let own = |path: &ItemPath| path.file_name().map(|name| name.to_string_lossy().into_owned());
    let name = match items {
        [one] => own(one).map(|name| split_ending(&name, kind).0.to_owned()),
        _ => own(folder),
    };
    name.unwrap_or_else(|| t("tools.archive.name.usual").into())
}

impl Render for Form {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let is_zip = self.format == Format::Zip;
        let row = |label: &'static str, inside: gpui::AnyElement, note: Option<SharedString>| {
            div()
                .flex()
                .flex_col()
                .gap(px(7.))
                .child(div().text_size(letters(13., cx)).text_color(colors.muted).child(t(label)))
                .child(inside)
                .children(note.map(|note| {
                    let id = SharedString::from(format!("{label}-note"));
                    div()
                        .id(id)
                        .role(Role::Status)
                        .aria_label(note.clone())
                        .text_size(letters(13., cx))
                        .text_color(colors.muted)
                        .child(note)
                }))
        };
        let name = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(field(&self.name, Input::new(&self.name).aria_label(t("tools.archive.name")), cx))
            .child(div().flex_none().text_color(colors.muted).child(self.format.ending()));
        let change = cx.entity();
        let format = choice(
            "tools.archive.format",
            self.format,
            [
                (Format::Zip, "tools.archive.format.zip"),
                (Format::SevenZip, "tools.archive.format.7z"),
                (Format::TarZst, "tools.archive.format.zst"),
            ],
            move |format, _, cx| {
                change.update(cx, |form, cx| {
                    form.format = format;
                    form.problem = form.check(cx).err();
                    cx.notify();
                });
            },
            cx,
        );
        let change = cx.entity();
        let level = choice(
            "tools.archive.level",
            self.level,
            [
                (Level::Fast, "tools.archive.level.fast"),
                (Level::Normal, "tools.archive.level.normal"),
                (Level::Small, "tools.archive.level.small"),
            ],
            move |level, _, cx| {
                change.update(cx, |form, cx| {
                    form.level = level;
                    cx.notify();
                });
            },
            cx,
        );
        let change = cx.entity();
        let parts = choice(
            "tools.archive.parts",
            self.part_size,
            PARTS,
            move |size, _, cx| {
                change.update(cx, |form, cx| {
                    form.part_size = size;
                    cx.notify();
                });
            },
            cx,
        );
        let password = Input::new(&self.password).mask_toggle().aria_label(t("tools.archive.password"));
        let password = field(&self.password, password, cx);
        let format_note = match self.format {
            Format::Zip => "tools.archive.format.zip.why",
            Format::SevenZip => "tools.archive.format.7z.why",
            Format::TarZst => "tools.archive.format.zst.why",
        };
        let title = match self.items.as_slice() {
            [_] => t("tools.archive").to_owned(),
            many => t_with("tools.archive.many", number(many.len())),
        };
        let cancel = text_button("archive-cancel", t("tools.cancel"), false, cx)
            .debug_selector(|| "archive-cancel".into())
            .on_click(|_, window, cx| window.close_dialog(cx));
        let make = text_button("archive-make", t("tools.archive.make"), true, cx)
            .debug_selector(|| "archive-make".into())
            .on_click(cx.listener(|this, _, window, cx| this.make(window, cx)));
        let fields = div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(row("tools.archive.name", name.into_any_element(), None))
            .children(self.problem.map(|problem| {
                div()
                    .id("archive-problem")
                    .role(Role::Alert)
                    .aria_label(t(problem))
                    .text_size(letters(13., cx))
                    .text_color(colors.danger)
                    .child(t(problem))
            }))
            .child(row(
                "tools.archive.format",
                div().flex().child(format).into_any_element(),
                Some(t(format_note).into()),
            ))
            .child(row("tools.archive.level", div().flex().child(level).into_any_element(), None))
            .when(is_zip, |form| {
                let has_one = !self.password.read(cx).value().is_empty();
                let note = has_one.then(|| t("tools.archive.password.why").into());
                form.child(row("tools.archive.password", password.into_any_element(), note))
            })
            .child(row(
                "tools.archive.parts",
                div()
                    .flex()
                    .child(div().flex_none().debug_selector(|| "archive-parts".into()).child(parts))
                    .into_any_element(),
                None,
            ));
        // In a low window the fields scroll, and the buttons stay in sight.
        let tallest = (window.viewport_size().height - px(200.)).max(px(120.));
        div()
            .debug_selector(|| "archive-form".into())
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(div().text_size(letters(20., cx)).font_weight(gpui::FontWeight(680.)).child(title))
            .child(div().max_h(tallest).child(fields).overflow_y_scrollbar())
            .child(div().flex().justify_end().gap(px(10.)).child(cancel).child(make))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/tools/archive.rs"]
mod tests;
