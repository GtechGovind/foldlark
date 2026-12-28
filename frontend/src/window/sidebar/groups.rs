//! Groups of pins: their titles, and the dialog that asks for a name.

use std::rc::Rc;

use backend_core::items::ItemPath;
use gpui::{
    AnyElement, App, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div, px,
};
use gpui_component::{
    Disableable, WindowExt,
    input::{Input, InputState},
};

use super::rows::right_click;
use crate::{
    app::Backend,
    menus::{self, Grouping},
    transfers::{WIDTH, body, question, sheet},
    ui::{
        controls::text_button,
        text::t,
        theme::{colors, sizes},
    },
    window::MainWindow,
};

/// Uses the name when there is one.
type Finish = Rc<dyn Fn(&mut Window, &mut App)>;

/// More letters would not fit in the sidebar.
const MOST_LETTERS: usize = 40;

/// Hears the name that was typed.
pub(in crate::window) type Named = Rc<dyn Fn(String, &mut Window, &mut App)>;

impl MainWindow {
    /// All pins, with a title in front of each group.
    pub(super) fn pin_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        let mut last = None;
        for (at, pin) in self.sidebar.pins.iter().enumerate() {
            if pin.group != last {
                rows.extend(pin.group.clone().map(|group| self.group_title(group, cx)));
                last.clone_from(&pin.group);
            }
            rows.extend(self.pin_row(at, cx));
        }
        rows
    }

    fn group_title(&self, group: String, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let title = div()
            .id(gpui::SharedString::from(format!("group-{group}")))
            .role(Role::Heading)
            .aria_label(group.clone())
            .flex_none()
            .mt(px(6.))
            .px(px(13.))
            .py(px(3.))
            .truncate()
            .text_size(px(sizes(cx).text - 2.))
            .text_color(colors.muted)
            .child(group.clone());
        let title = right_click(title, cx, move |_, cx| {
            let (this, group) = (cx.weak_entity(), group.clone());
            menus::pin_group_menu(Rc::new(move |wants, window, cx| {
                let (this, group) = (this.clone(), group.clone());
                match wants {
                    Grouping::Name => {
                        let old = group.clone();
                        ask_name(&GROUP, old, window, cx, rename(this, group));
                    }
                    _ => rename(this, group)(String::new(), window, cx),
                }
            }))
        });
        title.into_any_element()
    }

    /// The names of all groups, in their order.
    pub(super) fn groups(&self) -> Vec<String> {
        let mut groups: Vec<String> = self.sidebar.pins.iter().filter_map(|pin| pin.group.clone()).collect();
        groups.dedup();
        groups
    }

    pub(super) fn group_pin(
        &mut self,
        item: &ItemPath,
        group: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = Backend::engine(cx).home.group_pin(item, group);
        self.tell_failures(saved, |_| "window.pins_not_saved", window, cx);
    }
}

/// An empty name takes the pins out of the group.
fn rename(this: WeakEntity<MainWindow>, group: String) -> Named {
    Rc::new(move |name, window, cx| {
        // The window may be closing.
        let _ = this.update(cx, |this, cx| {
            let saved = Backend::engine(cx).home.rename_group(&group, Some(name));
            this.tell_failures(saved, |_| "window.pins_not_saved", window, cx);
        });
    })
}

/// What a pin's menu chose for its group.
pub(super) fn regroup(this: WeakEntity<MainWindow>, item: ItemPath) -> menus::Heard<Grouping> {
    Rc::new(move |wants, window, cx| {
        let (this, item) = (this.clone(), item.clone());
        let put: Named = Rc::new(move |name, window, cx| {
            // The window may be closing.
            let _ = this.update(cx, |this, cx| this.group_pin(&item, Some(name), window, cx));
        });
        match wants {
            Grouping::Name => ask_name(&GROUP, String::new(), window, cx, put),
            Grouping::In(group) => put(group, window, cx),
            Grouping::Out => put(String::new(), window, cx),
        }
    })
}

/// How the dialog for a name looks. The texts are keys from `assets/languages`.
pub(in crate::window) struct Asked {
    pub icon: &'static str,
    pub title: &'static str,
    pub button: &'static str,
}

const GROUP: Asked = Asked { icon: "pin", title: "window.group.name", button: "window.group.save" };

/// Asks for a name. Nothing happens without one.
pub(in crate::window) fn ask_name(asked: &'static Asked, old: String, window: &mut Window, cx: &mut App, named: Named) {
    let input = cx.new(|cx| InputState::new(window, cx).default_value(old));
    let finish: Finish = {
        let input = input.clone();
        Rc::new(move |window, cx| {
            let name: String = input.read(cx).value().trim().chars().take(MOST_LETTERS).collect();
            if !name.is_empty() {
                window.close_dialog(cx);
                named(name, window, cx);
            }
        })
    };
    let shown = input.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let title = t(asked.title);
        let head = question(asked.icon, colors(cx).accent_text, title.into(), String::new(), cx);
        let field = div().child(Input::new(&shown).aria_label(title));
        let no =
            text_button("group-no", t("transfers.cancel"), false, cx).on_click(|_, window, cx| window.close_dialog(cx));
        let (entered, finish) = (finish.clone(), finish.clone());
        let yes = text_button("group-yes", t(asked.button), true, cx)
            .disabled(shown.read(cx).value().trim().is_empty())
            .on_click(move |_, window, cx| finish(window, cx));
        sheet(dialog, WIDTH, 24., title, body(head, Some(field), [no, yes]), cx).centered().on_ok(
            move |_, window, cx| {
                entered(window, cx);
                // It closes itself, once there is a name.
                false
            },
        )
    });
    input.update(cx, |input, cx| input.focus(window, cx));
}

#[cfg(test)]
#[path = "../../../tests/unit/window/sidebar/groups.rs"]
mod tests;
