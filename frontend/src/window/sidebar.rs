//! The sidebar: Home, Recycle Bin, and sections with pins, drives and network places.

use backend_core::{actions::ActionId, items::ItemPath, navigation::Place};
use backend_engine::{
    drives::{Drive, DriveKind},
    home::Pin,
};
use gpui::{
    AnyElement, App, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Task, WeakEntity, Window, div, px,
};
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};

use super::{
    MainWindow, opening,
    sections::{Section, Sections, Shown},
    sidebar_rows::action_row,
    tab_bar::DragLabel,
    words::settings_problem,
};
use crate::{
    app::Backend,
    ui::{controls::pressable, icons::icon, text::t, theme::colors},
};

pub struct Sidebar {
    pub sections: Sections,
    pub pins: Vec<Pin>,
    /// Kept up to date by the engine, sorted by letter.
    pub drives: Vec<Drive>,
    downloads: Option<ItemPath>,
    _drives: Task<()>,
    _pins: Task<()>,
}

/// A section on its way to another position.
struct DraggedSection(Section);

impl Sidebar {
    pub fn new(window: &mut Window, cx: &mut Context<MainWindow>) -> Self {
        let engine = Backend::engine(cx);
        // Without a thread there are no drives to show. The failure is logged by the engine.
        let drives = match engine.drives.watch() {
            Ok(drives) => cx.spawn(async move |this, cx| {
                while let Some(drives) = drives.next().await {
                    let update = this.update(cx, |this, cx| {
                        this.sidebar.drives = drives;
                        // The name of the drive makes the address wider.
                        this.show_address_end();
                        cx.notify();
                    });
                    if update.is_err() {
                        return;
                    }
                }
            }),
            Err(_) => Task::ready(()),
        };
        let news = engine.home.watch_pins();
        let pins = cx.spawn_in(window, async move |this, cx| {
            while let Ok(pins) = news.recv().await {
                let update = this.update(cx, |this, cx| {
                    this.sidebar.pins = pins;
                    cx.notify();
                });
                if update.is_err() {
                    return;
                }
            }
        });
        Self {
            sections: engine.settings.read(Sections::read),
            pins: engine.home.pins(),
            drives: Vec::new(),
            downloads: engine.shell.downloads(),
            _drives: drives,
            _pins: pins,
        }
    }
}

impl MainWindow {
    pub(super) fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let sections: Vec<AnyElement> = self
            .sidebar
            .sections
            .0
            .iter()
            .filter(|shown| !shown.is_hidden)
            .flat_map(|shown| self.section(*shown, cx))
            .collect();
        let (this, state) = (cx.weak_entity(), self.sidebar.sections.clone());
        let places = div()
            .id("places")
            .role(Role::Navigation)
            .aria_label(t("window.places"))
            .flex_1()
            .min_h_0()
            .px(px(8.))
            .py(px(10.))
            .flex()
            .flex_col()
            .gap(px(1.))
            .overflow_y_scroll()
            .child(self.place_row("home", "window.home", Place::Home, cx))
            .children(
                self.sidebar
                    .downloads
                    .clone()
                    .map(|folder| self.place_row("download", "window.downloads", Place::Folder(folder), cx)),
            )
            .child(self.place_row("trash", "window.recycle_bin", Place::RecycleBin, cx))
            .children(sections)
            .context_menu(move |menu, _, _| hidden_menu(menu, &state, &this));
        div()
            .w(px(226.))
            .flex_none()
            .flex()
            .flex_col()
            .bg(colors.sidebar)
            .border_r_1()
            .border_color(colors.line)
            .child(places)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .p(px(8.))
                    .child(action_row("gear", "window.open_settings", ActionId::OpenSettings, cx).flex_1())
                    .child(self.action_button("help", "action.show_help", ActionId::ShowHelp, cx)),
            )
    }

    fn section(&self, shown: Shown, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let rows: Vec<AnyElement> = match shown.section {
            // A title without rows says nothing.
            Section::Pinned if self.sidebar.pins.is_empty() => return Vec::new(),
            Section::Pinned if !shown.is_folded => {
                (0..self.sidebar.pins.len()).filter_map(|at| self.pin_row(at, cx)).collect()
            }
            Section::Pinned => Vec::new(),
            Section::Drives | Section::Elsewhere => {
                let is_elsewhere = shown.section == Section::Elsewhere;
                let drives = self.sidebar.drives.iter();
                let own: Vec<&Drive> =
                    drives.filter(|drive| (drive.kind == DriveKind::Network) == is_elsewhere).collect();
                // Most people have no network places, so an empty title would only be in the way.
                if own.is_empty() {
                    return Vec::new();
                }
                own.into_iter().map(|drive| self.drive_row(drive, cx)).collect()
            }
        };
        let title = self.section_title(shown, cx).into_any_element();
        if shown.is_folded { vec![title] } else { [title].into_iter().chain(rows).collect() }
    }

    fn section_title(&self, shown: Shown, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let (section, title) = (shown.section, t(shown.section.title()));
        let this = cx.weak_entity();
        let sections = &self.sidebar.sections;
        let neighbours = [false, true].map(|after| sections.neighbour(section, after));
        pressable(("section", section as usize), title, cx)
            .aria_expanded(!shown.is_folded)
            .mt(px(6.))
            .h(px(28.))
            .flex_none()
            .px(px(9.))
            .gap(px(6.))
            .rounded(px(7.))
            .text_size(px(12.))
            .font_weight(gpui::FontWeight(500.))
            .text_color(colors.muted)
            .hover(|title| title.bg(colors.raised))
            .child(div().flex_1().child(title))
            .child(
                icon(if shown.is_folded { "chevron-right" } else { "chevron-down" }, px(12.)).text_color(colors.muted),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.change_sections(
                    |sections| sections.change(section, |shown| shown.is_folded = !shown.is_folded),
                    window,
                    cx,
                );
            }))
            .on_drag(DraggedSection(section), move |_, _, _, cx| cx.new(|_| DragLabel(title.into())))
            .drag_over::<DraggedSection>(move |style, _, _, _| style.bg(colors.raised))
            .on_drop(cx.listener(move |this, dragged: &DraggedSection, window, cx| {
                let dragged = dragged.0;
                this.change_sections(|sections| sections.move_to(dragged, section), window, cx);
            }))
            .context_menu(move |menu, _, _| {
                let moves = [("window.move_up", neighbours[0]), ("window.move_down", neighbours[1])];
                let menu = moves.into_iter().fold(menu, |menu, (label, target)| {
                    let item = section_item(t(label), &this, move |sections| {
                        if let Some(target) = target {
                            sections.move_to(section, target);
                        }
                    });
                    menu.item(item.disabled(target.is_none()))
                });
                menu.item(section_item(t("window.section.hide"), &this, move |sections| {
                    sections.change(section, |shown| shown.is_hidden = true);
                }))
            })
    }

    pub(super) fn change_sections(
        &mut self,
        change: impl FnOnce(&mut Sections),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        change(&mut self.sidebar.sections);
        cx.notify();
        let sections = self.sidebar.sections.clone();
        let shown = sections.clone();
        // Later, because this window is in the middle of an update.
        cx.defer(move |cx| opening::show_sections(&shown, cx));
        let saved = Backend::engine(cx).settings.change_later(move |settings| sections.write(settings));
        self.tell_failures(saved, settings_problem, window, cx);
    }
}

fn section_item(
    label: &'static str,
    this: &WeakEntity<MainWindow>,
    change: impl Fn(&mut Sections) + 'static,
) -> PopupMenuItem {
    let this = this.clone();
    PopupMenuItem::new(label).on_click(move |_, window: &mut Window, cx: &mut App| {
        // The window may be closing.
        let _ = this.update(cx, |this, cx| this.change_sections(&change, window, cx));
    })
}

/// Shows and hides sections. This is how a hidden one comes back.
fn hidden_menu(menu: PopupMenu, sections: &Sections, this: &WeakEntity<MainWindow>) -> PopupMenu {
    sections.0.iter().fold(menu.label(t("window.section.choose")), |menu, shown| {
        let section = shown.section;
        let item = section_item(t(section.title()), this, move |sections| {
            sections.change(section, |shown| shown.is_hidden = !shown.is_hidden);
        });
        menu.item(item.checked(!shown.is_hidden))
    })
}
