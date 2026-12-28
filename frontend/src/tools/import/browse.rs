//! The files and folders of a phone, to copy only some of them.

use std::{collections::HashSet, ops::Range};

use backend_core::items::{Item, ItemKind, SortOrder, sort_items};
use backend_engine::operations::{Import, Phone, PhoneItem, Source, What};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement,
    Styled, Task, UniformListScrollHandle, Window, div, prelude::FluentBuilder, px, uniform_list,
};
use gpui_component::{Disableable, scroll::Scrollbar};

use super::{ImportView, draw::reason};
use crate::{
    app::Backend,
    files::{kind_icon, words::Kind},
    ui::{
        controls::{component_icon, icon_button, pressable, text_button},
        icons::icon,
        motion::spinner,
        text::{number, size, t, t_with},
        theme::{colors, letters, sizes},
    },
};

pub struct Browse {
    phone: Phone,
    /// The open folder and those around it, by id and name. Empty is the phone itself.
    above: Vec<(String, String)>,
    /// Folders first, then by name.
    items: Vec<PhoneItem>,
    chosen: HashSet<String>,
    is_reading: bool,
    problem: Option<&'static str>,
    scroll: UniformListScrollHandle,
    _reading: Task<()>,
}

impl ImportView {
    pub(super) fn browse(&mut self, above: Vec<(String, String)>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Source::Phone(phone)) = self.chosen.clone() else { return };
        // The row that was pressed goes away, and the keyboard must not go with it.
        self.focus.focus(window, cx);
        let folder = above.last().map(|(id, _)| id.clone());
        let reading = Backend::engine(cx).cameras.inside(phone.clone(), folder);
        let is_reading = reading.is_ok();
        let task = reading.map(|reading| {
            cx.spawn(async move |this, cx| {
                while let Some(items) = reading.next().await {
                    if this.update(cx, |this: &mut Self, cx| this.show_items(items, cx)).is_err() {
                        return;
                    }
                }
                // The page may be closed by now.
                let _ = this.update(cx, |this, cx| {
                    this.browse.iter_mut().for_each(|browse| browse.is_reading = false);
                    cx.notify();
                });
            })
        });
        self.browse = Some(Browse {
            phone,
            above,
            items: Vec::new(),
            chosen: HashSet::new(),
            is_reading,
            problem: (!is_reading).then_some("failed"),
            scroll: UniformListScrollHandle::new(),
            _reading: task.unwrap_or(Task::ready(())),
        });
        cx.notify();
    }

    fn show_items(&mut self, items: Result<Vec<PhoneItem>, &'static str>, cx: &mut Context<Self>) {
        let Some(browse) = &mut self.browse else { return };
        match items {
            Ok(items) => {
                browse.items.extend(items);
                sort(&mut browse.items);
            }
            Err(code) => browse.problem = Some(code),
        }
        cx.notify();
    }

    fn toggle(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(browse) = &mut self.browse else { return };
        if !browse.chosen.remove(id) {
            browse.chosen.insert(id.into());
        }
        cx.notify();
    }

    fn toggle_all(&mut self, cx: &mut Context<Self>) {
        let Some(browse) = &mut self.browse else { return };
        if browse.chosen.len() == browse.items.len() {
            browse.chosen.clear();
        } else {
            browse.chosen = browse.items.iter().map(|item| item.id.clone()).collect();
        }
        cx.notify();
    }

    fn copy_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(browse) = &self.browse else { return };
        let items: Vec<_> = browse.items.iter().filter(|item| browse.chosen.contains(&item.id)).cloned().collect();
        let from = Source::Phone(browse.phone.clone());
        self.ask_folder(window, cx, |this, to, window, cx| {
            this.work(Import { from, what: What::These(items), to }, window, cx);
        });
    }

    /// One folder further out, and from the phone itself back to the page.
    pub(super) fn go_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(browse) = &mut self.browse else { return };
        let mut above = std::mem::take(&mut browse.above);
        if above.pop().is_some() {
            return self.browse(above, window, cx);
        }
        self.browse = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn files_of_phone(&self, browse: &Browse, cx: &mut Context<Self>) -> AnyElement {
        let count = browse.items.len();
        let content = if let Some(code) = browse.problem {
            words(t(reason(code)), cx)
        } else if count == 0 && !browse.is_reading {
            words(t("tools.import.empty"), cx)
        } else {
            let rows = uniform_list(
                "phone-files",
                count,
                cx.processor(|this, rows: Range<usize>, _, cx| this.file_rows(rows, cx)),
            );
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(rows.track_scroll(&browse.scroll).size_full())
                .child(Scrollbar::vertical(&browse.scroll))
                .into_any_element()
        };
        div()
            .id("phone")
            .role(Role::List)
            .aria_label(t("tools.import.files"))
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(self.browse_head(browse, cx))
            .child(content)
            .into_any_element()
    }

    fn browse_head(&self, browse: &Browse, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let name = browse.above.last().map_or(browse.phone.name.as_str(), |(_, name)| name);
        let name = if name.is_empty() { t("tools.import.phone") } else { name }.to_owned();
        let chosen = browse.chosen.len();
        let copy = match chosen {
            0 => t("tools.import.copy").to_owned(),
            _ => t_with("tools.import.copy_count", number(chosen)),
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .child(
                icon_button("phone-up", "up", t("tools.import.up"))
                    .on_click(cx.listener(|this, _, window, cx| this.go_up(window, cx))),
            )
            .child(div().flex_1().min_w(px(80.)).truncate().font_weight(FontWeight(640.)).child(name))
            .children(browse.is_reading.then(|| spinner(18., cx)))
            .child(
                text_button("phone-all", t("tools.import.all"), false, cx)
                    .disabled(browse.items.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_all(cx))),
            )
            .child(
                text_button("phone-copy", copy, true, cx)
                    .icon(component_icon("copy"))
                    .disabled(chosen == 0)
                    .on_click(cx.listener(|this, _, window, cx| this.copy_chosen(window, cx))),
            )
    }

    fn file_rows(&self, rows: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(browse) = &self.browse else { return Vec::new() };
        rows.filter_map(|at| Some(self.file_row(at, browse, browse.items.get(at)?, cx))).collect()
    }

    /// A folder opens and a file is chosen by its name. The box in front chooses both.
    fn file_row(&self, at: usize, browse: &Browse, item: &PhoneItem, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let is_chosen = browse.chosen.contains(&item.id);
        let kind = match item.name.rsplit_once('.') {
            _ if item.is_folder => Kind::Folder,
            Some((_, ending)) => Kind::of_ending(ending),
            None => Kind::Other,
        };
        let facts = if item.is_folder { String::new() } else { size(item.size) };
        let (id, whole) = (item.id.clone(), item.clone());
        let check = pressable(("choose", at), t_with("tools.import.select", &item.name), cx)
            .debug_selector(move || format!("choose-{at}"))
            .role(Role::CheckBox)
            .aria_toggled(is_chosen.into())
            .size(px(28.))
            .flex_none()
            .justify_center()
            .rounded(px(8.))
            .cursor_pointer()
            .child(
                div()
                    .size(px(18.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.))
                    .border_1()
                    .border_color(if is_chosen { colors.accent } else { colors.muted })
                    .when(is_chosen, |square| {
                        square.bg(colors.accent).child(icon("check", px(14.)).text_color(colors.on_accent))
                    }),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(&id, cx)));
        let name = pressable(("phone-file", at), format!("{}, {facts}", item.name), cx)
            .debug_selector(move || format!("phone-file-{at}"))
            .flex_1()
            .min_w_0()
            .h_full()
            .gap(px(12.))
            .px(px(8.))
            .rounded(px(10.))
            .cursor_pointer()
            .hover(|row| row.bg(colors.selected))
            .child(kind_icon(kind, 20., cx))
            .child(div().flex_1().min_w_0().truncate().child(item.name.clone()))
            .child(div().flex_none().text_size(letters(13., cx)).text_color(colors.muted).child(facts))
            .on_click(cx.listener(move |this, _, window, cx| match (&this.browse, whole.is_folder) {
                (Some(browse), true) => {
                    let mut above = browse.above.clone();
                    above.push((whole.id.clone(), whole.name.clone()));
                    this.browse(above, window, cx);
                }
                _ => this.toggle(&whole.id, cx),
            }));
        div()
            .h(px(sizes(cx).row.max(36.)))
            .w_full()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(check)
            .child(name)
            .into_any_element()
    }
}

fn words(text: &'static str, cx: &gpui::App) -> AnyElement {
    div()
        .id("phone-words")
        .role(Role::Status)
        .aria_label(text)
        .text_color(colors(cx).muted)
        .child(text)
        .into_any_element()
}

/// In the same order as the files of a folder.
fn sort(items: &mut Vec<PhoneItem>) {
    let as_item = |item: &PhoneItem| Item {
        name: item.name.clone(),
        kind: if item.is_folder { ItemKind::Folder } else { ItemKind::File },
        size: item.size,
        modified: None,
        hidden: false,
        system: false,
        cloud_only: false,
    };
    let named: Vec<_> = items.iter().map(as_item).collect();
    if let Some(order) = sort_items(&named, SortOrder::default(), &|| false) {
        *items = order.into_iter().map(|at| std::mem::take(&mut items[at])).collect();
    }
}

#[cfg(test)]
impl Browse {
    pub fn is_reading(&self) -> bool {
        self.is_reading
    }

    pub fn problem(&self) -> Option<&'static str> {
        self.problem
    }

    pub fn depth(&self) -> usize {
        self.above.len()
    }

    pub fn chosen_names(&self) -> Vec<String> {
        self.items.iter().filter(|item| self.chosen.contains(&item.id)).map(|item| item.name.clone()).collect()
    }
}

#[cfg(test)]
impl ImportView {
    pub fn pretend(&mut self, items: Vec<PhoneItem>, cx: &mut Context<Self>) {
        self.browse.iter_mut().for_each(|browse| browse.problem = None);
        self.show_items(Ok(items), cx);
    }
}
