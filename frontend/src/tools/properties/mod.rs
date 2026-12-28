//! The properties window: everything about the chosen files, with what can be changed.
//!
//! Changes are only collected here. Save hands them to the transfers screen as one job, so they can be undone,
//! and Cancel leaves everything as it was.

mod details;
mod draw;
mod drive;
mod general;
mod hood;
mod safety;
mod special;
#[cfg(test)]
#[path = "../../../tests/unit/tools/properties.rs"]
mod tests;

use std::collections::BTreeMap;

use backend_core::{items::ItemPath, operations::edits::Field};
use backend_engine::properties::{Contents, Detail, Event, Facts, Value};
use gpui::{App, AppContext, Context, Entity, Subscription, Task, Window};
use gpui_component::{
    WindowExt,
    dialog::DialogId,
    input::{InputEvent, InputState},
};

use crate::{
    app::{Backend, Command, FileWork, Run},
    ui::text::t,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    General,
    Details,
    Safety,
    Hood,
}

/// A box to type in. It is made once its value is known.
struct TextBox {
    field: Field,
    input: Entity<InputState>,
    _typed: Subscription,
}

pub struct Properties {
    items: Vec<ItemPath>,
    run: Run,
    /// `None` while it is being read.
    facts: Option<Facts>,
    details: Option<Vec<Detail>>,
    contents: Contents,
    drive: drive::Known,
    failed: Option<&'static str>,
    page: Page,
    /// What the user wants different, until Save.
    changes: BTreeMap<Field, Option<String>>,
    /// The changes go for everything inside folders too.
    inside: bool,
    /// Something typed that cannot be saved.
    is_wrong: bool,
    boxes: Vec<TextBox>,
    safety: safety::Safety,
    safety_reader: Task<()>,
    under: hood::Under,
    hood_reader: Task<()>,
    sum_reader: Task<()>,
    dialog: Option<DialogId>,
    /// Dropping it stops the reading.
    _reader: Task<()>,
}

/// Shows everything about `items` in `window`.
pub fn show(items: Vec<ItemPath>, run: Run, window: &mut Window, cx: &mut App) -> Entity<Properties> {
    let view = cx.new(|cx| Properties::new(items, run, window, cx));
    view.update(cx, |view, cx| view.open(window, cx));
    view
}

impl Properties {
    fn new(items: Vec<ItemPath>, run: Run, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let reading = Backend::engine(cx).properties.open(items.clone(), &details::NAMES);
        let reader = cx.spawn_in(window, async move |this, cx| {
            let Ok(reading) = reading else {
                // The window may be closed by now, here and below.
                let _ = this.update(cx, |this, cx| {
                    this.failed = Some("failed");
                    cx.notify();
                });
                return;
            };
            while let Some(event) = reading.next().await {
                let heard = this.update_in(cx, |this, window, cx| {
                    this.hear(event, window, cx);
                    cx.notify();
                });
                if heard.is_err() {
                    return;
                }
            }
        });
        Self {
            items,
            run,
            facts: None,
            details: None,
            contents: Contents::default(),
            drive: drive::Known::default(),
            failed: None,
            page: Page::General,
            changes: BTreeMap::new(),
            inside: false,
            is_wrong: false,
            boxes: Vec::new(),
            safety: safety::Safety::default(),
            safety_reader: Task::ready(()),
            under: hood::Under::default(),
            hood_reader: Task::ready(()),
            sum_reader: Task::ready(()),
            dialog: None,
            _reader: reader,
        }
    }

    fn open_page(&mut self, page: Page, window: &Window, cx: &mut Context<Self>) {
        self.page = page;
        match page {
            Page::Safety => self.read_safety(window, cx),
            Page::Hood => self.read_hood(window, cx),
            Page::General | Page::Details => {}
        }
        cx.notify();
    }

    fn hear(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Facts(facts) => {
                self.facts = Some(*facts);
                self.add_shortcut_boxes(window, cx);
            }
            Event::Contents(contents) => self.contents = contents,
            Event::Drive(volume) => self.drive.volume = Some(volume),
            Event::Disk(report) => self.drive.disk = Some(report),
            Event::Failed(code) => self.failed = Some(code),
            Event::Details(details) => {
                for detail in details.iter().filter(|detail| detail.can_change) {
                    if details::is_text(detail.name) {
                        self.add_box(Field::Detail(detail.name.into()), &detail.value, window, cx);
                    }
                }
                self.details = Some(details);
            }
        }
    }

    fn add_box(&mut self, field: Field, value: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let hint = if *value == Value::Different { t("properties.different") } else { "" };
        let text = value.text().unwrap_or_default().to_owned();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text).placeholder(hint));
        let typed = {
            let field = field.clone();
            cx.subscribe_in(&input, window, move |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();
                    this.change(field.clone(), Some(text).filter(|text| !text.trim().is_empty()), cx);
                }
                InputEvent::PressEnter { .. } => this.save(window, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            })
        };
        self.boxes.push(TextBox { field, input, _typed: typed });
    }

    /// What a field has now, before any change.
    fn before(&self, field: &Field) -> Option<&Value> {
        if let Field::Detail(name) = field {
            return self.details.iter().flatten().find(|detail| detail.name == name).map(|detail| &detail.value);
        }
        self.facts.as_ref()?.fields.iter().find(|(known, _)| known == field).map(|(_, value)| value)
    }

    /// What it would have after Save.
    fn now(&self, field: &Field) -> Option<Value> {
        match self.changes.get(field) {
            Some(wanted) => Some(Value::Same(wanted.clone())),
            None => self.before(field).cloned(),
        }
    }

    /// Remembers a wish. Going back to what it was is none.
    fn change(&mut self, field: Field, wanted: Option<String>, cx: &mut Context<Self>) {
        let is_as_before = match self.before(&field) {
            Some(Value::Same(before)) => field.is_same(before.as_deref(), wanted.as_deref()),
            // An empty box beside "Different" was not used.
            Some(Value::Different) => wanted.is_none() && matches!(field, Field::Detail(_)),
            None => true,
        };
        if is_as_before {
            self.changes.remove(&field);
        } else {
            self.changes.insert(field, wanted);
        }
        self.is_wrong = self.changes.iter().any(|(field, wanted)| details::is_wrong(field, wanted.as_deref()));
        cx.notify();
    }

    /// Forgets a wish.
    fn leave_as_it_was(&mut self, field: &Field, cx: &mut Context<Self>) {
        self.changes.remove(field);
        cx.notify();
    }

    fn can_save(&self) -> bool {
        !self.changes.is_empty() && !self.is_wrong
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_save() {
            return;
        }
        let changes = std::mem::take(&mut self.changes).into_iter().collect();
        let work = FileWork::Edit { items: self.items.clone(), changes, inside: self.inside };
        self.close(window, cx);
        // The transfers screen tells about problems, and can try again.
        let run = self.run.clone();
        window.defer(cx, move |window, cx| run(Command::Work(work), window, cx));
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.dialog.take() {
            window.close_dialog_by_id(dialog, cx);
        }
    }
}
