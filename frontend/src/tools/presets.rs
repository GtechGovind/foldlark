//! Steps of a batch rename that are saved under a name.

use backend_core::operations::rename_rules::RenamePreset;
use gpui::{App, AppContext, Context, Focusable, SharedString, Window};
use gpui_component::input::{InputEvent, InputState};

use super::BatchRename;
use crate::{
    app::{self, Backend},
    menus::{Menu, Row},
    ui::text::t,
};

impl BatchRename {
    pub(super) fn presets_menu(&self, cx: &mut Context<Self>) -> Menu {
        let presets = Backend::engine(cx).settings.read(|settings| settings.rename_presets.clone());
        let row = |preset: &RenamePreset, work: fn(&mut Self, &RenamePreset, &mut Window, &mut Context<Self>)| {
            let (page, preset) = (cx.weak_entity(), preset.clone());
            let name = Some(SharedString::from(preset.name.clone()));
            let work = move |window: &mut Window, cx: &mut App| {
                // The page may be closed by now.
                let _ = page.update(cx, |page, cx| work(page, &preset, window, cx));
            };
            Row { name, icon: None, ..Row::run("", "tools.rename.presets", work) }
        };
        let used = |preset| row(preset, |page, preset, window, cx| page.use_rules(preset.rules.clone(), window, cx));
        let deleted = |preset| {
            row(preset, |_, preset, _, cx| {
                let name = preset.name.clone();
                app::change_settings(move |settings| settings.rename_presets.retain(|preset| preset.name != name), cx);
            })
        };
        let page = cx.weak_entity();
        let save = Row::run("plus", "tools.rename.presets.save", move |window, cx| {
            let _ = page.update(cx, |page, cx| page.ask_name(window, cx));
        });
        if presets.is_empty() {
            return Menu::new(vec![vec![Row::note("tools.rename.presets.none")], vec![save]]);
        }
        let delete =
            Row::sub("trash", "tools.rename.presets.delete", Menu::new(vec![presets.iter().map(deleted).collect()]));
        Menu::new(vec![presets.iter().map(used).collect(), vec![save, delete]])
    }

    fn ask_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("tools.rename.presets.name")));
        input.read(cx).focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&input, window, |page, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => page.save(window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        self.saving = Some((input, events));
        cx.notify();
    }

    pub(super) fn has_name(&self, cx: &App) -> bool {
        self.saving.as_ref().is_some_and(|(input, _)| !input.read(cx).value().trim().is_empty())
    }

    /// Saves the steps. Others with the same name are replaced.
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_name(cx) {
            return;
        }
        let Some((input, _)) = self.saving.take() else { return };
        let preset = RenamePreset { name: input.read(cx).value().trim().to_owned(), rules: self.rules() };
        app::change_settings(
            move |settings| {
                let presets = &mut settings.rename_presets;
                match presets.iter_mut().find(|other| other.name == preset.name) {
                    Some(other) => *other = preset,
                    None => presets.push(preset),
                }
            },
            cx,
        );
        self.focus(window, cx);
        cx.notify();
    }
}
