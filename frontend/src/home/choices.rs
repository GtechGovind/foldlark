//! What the user decides on Home: "never suggest" rules, and pins, which are not suggested as well.

use std::io;

use backend_core::{home::Never, items::ItemKind};
use backend_engine::{
    Running,
    home::{Pin, hides},
};
use gpui::{Context, SharedString};

use super::{HomeView, Message, words};
use crate::ui::text::{t, t_with};

impl HomeView {
    /// Hides something for good. It leaves the screen now, before anything is saved or ranked again.
    pub(super) fn never_suggest(&mut self, rule: Never, what: SharedString, cx: &mut Context<Self>) {
        let saving = self.engine.never_suggest(rule.clone());
        for list in [&mut self.files, &mut self.folders] {
            list.retain(|item| !hides(&rule, &item.path, item.kind));
        }
        self.groups.retain(|group| !group.files.iter().any(|file| hides(&rule, file, ItemKind::File)));
        for device in &mut self.devices {
            device.files.retain(|item| !hides(&rule, &item.path, item.kind));
        }
        if let Never::App(id) = &rule {
            self.apps.retain(|app| app.id != *id);
            self.groups.retain(|group| !group.apps.contains(id));
        }
        self.arrange(cx);
        self.message = Some(Message { text: t_with("home.never.done", what).into(), undo: Some(rule) });
        self.after_choice(saving, cx);
    }

    /// Takes a rule back.
    pub(super) fn suggest_again(&mut self, rule: &Never, cx: &mut Context<Self>) {
        self.message = None;
        let saving = self.engine.suggest_again(rule);
        self.after_choice(saving, cx);
    }

    /// Replaces the page that may be on its way, because it was ranked with the old rules.
    fn after_choice(&mut self, saving: io::Result<Running<&'static str>>, cx: &mut Context<Self>) {
        self.read_rules();
        self.load_page(cx);
        self.watch_saving(saving, cx);
        cx.notify();
    }

    pub(super) fn read_rules(&mut self) {
        let name = |rule: Never| {
            let app = if let Never::App(id) = &rule { self.engine.app_name(id) } else { None };
            // A removed app has no name any more. Its id is all that is left.
            let name = app.map_or_else(|| words::hidden(&rule), SharedString::from);
            (rule, name)
        };
        self.hidden = self.engine.never_rules().into_iter().map(name).collect();
    }

    /// Tells the user when a choice could not be saved. The engine has logged it.
    pub(super) fn watch_saving(&mut self, saving: io::Result<Running<&'static str>>, cx: &mut Context<Self>) {
        let Ok(saving) = saving else { return self.say("home.error.start", cx) };
        cx.spawn(async move |this, cx| {
            if saving.next().await.is_some() {
                // The window may be closing. Then nobody is left to tell.
                let _ = this.update(cx, |this, cx| this.say("home.error.save", cx));
            }
        })
        .detach();
    }

    pub(super) fn show_pins(&mut self, pins: Vec<Pin>, cx: &mut Context<Self>) {
        // A pinned item is no longer suggested, and an unpinned one may be. A new order changes neither.
        let same = pins.len() == self.pins.len() && pins.iter().all(|pin| self.pins.contains(&pin.path));
        if same {
            return;
        }
        self.files.retain(|item| pins.iter().all(|pin| pin.path != item.path));
        self.folders.retain(|item| pins.iter().all(|pin| pin.path != item.path));
        self.pins = pins.into_iter().map(|pin| pin.path).collect();
        self.arrange(cx);
        self.load_page(cx);
        cx.notify();
    }

    /// Shows a short text at the bottom. `key` is from the language file.
    pub(super) fn say(&mut self, key: &'static str, cx: &mut Context<Self>) {
        self.message = Some(Message { text: t(key).into(), undo: None });
        cx.notify();
    }
}
