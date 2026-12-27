//! Parts of other programs that were slow or crashed, on the page "Files and folders". Each can be turned off.

use backend_core::settings::{AddOn, Trouble};
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, Window, div};

use super::{SettingsView, controls::switch, draw::row};
use crate::{app::Backend, ui::text::t_with};

impl SettingsView {
    /// Menus may have added some while the page was open.
    pub(super) fn read_add_ons(&mut self, cx: &mut Context<Self>) {
        self.now.add_ons = Backend::engine(cx).settings.read(|settings| settings.add_ons.clone());
        cx.notify();
    }

    /// `None` when all of them behaved.
    pub(super) fn add_on_list(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rows: Vec<_> = self.now.add_ons.iter().map(|add_on| one(add_on, cx)).collect();
        (!rows.is_empty()).then(|| div().children(rows).into_any_element())
    }
}

fn one(add_on: &AddOn, cx: &mut Context<SettingsView>) -> impl IntoElement + use<> {
    let state = match add_on.trouble {
        Some(Trouble::Slow) => "settings.add_on.slow",
        Some(Trouble::Crashed) => "settings.add_on.crashed",
        None => "settings.add_on.off",
    };
    let (id, view) = (add_on.id.clone(), cx.weak_entity());
    let change = move |is_on, _: &mut Window, cx: &mut App| {
        let id = id.clone();
        // The page may be closed by now.
        let _ = view.update(cx, |view, cx| view.change(move |settings| settings.use_add_on(&id, is_on), cx));
    };
    row(t_with(state, &add_on.name), switch(t_with("settings.add_on.use", &add_on.name), !add_on.is_off, change, cx))
}
