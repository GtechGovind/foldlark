//! The sidebar: Home, Recycle Bin, and sections with pins, drives, and places on other computers.

mod elsewhere;
pub(in crate::window) mod groups;
pub(in crate::window) mod rail;
pub(in crate::window) mod rows;
pub(in crate::window) mod sections;
mod tree;

use backend_core::{actions::ActionId, items::ItemPath, navigation::Place, organise::ListKind};
use backend_engine::{drives::Drive, home::Pin, places::CloudRoot};
use gpui::{
    AnyElement, App, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Task, WeakEntity, Window, div, px, relative,
};
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};

use crate::window::{
    MainWindow, opening,
    sidebar::sections::{Section, Sections, Shown},
    tabs::bar::DragLabel,
    words::settings_problem,
};
use crate::{
    app::Backend,
    tools,
    ui::{
        controls::{icon_button, pressable, with_shortcut},
        icons::icon,
        text::t,
        theme::{colors, sizes},
    },
};

pub struct Sidebar {
    pub sections: Sections,
    pub pins: Vec<Pin>,
    /// Kept up to date by the engine, sorted by letter.
    pub drives: Vec<Drive>,
    /// The folders of cloud services that are set up now.
    pub cloud: Vec<CloudRoot>,
    /// The Linux systems on this PC, by their names. Showing them does not start them.
    pub linux: Vec<String>,
    downloads: Option<ItemPath>,
    /// The list beside the rail of a small window.
    pub popup: Option<rail::Popup>,
    tree: tree::TreeView,
    _drives: Task<()>,
    _linux: Task<()>,
    _pins: Task<()>,
    _cloud: Task<()>,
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
                        this.panes.values().for_each(|pane| pane.drives_changed(&drives, cx));
                        this.sidebar.drives = drives;
                        this.follow_tree(cx);
                        cx.notify();
                    });
                    if update.is_err() {
                        return;
                    }
                }
            }),
            Err(_) => Task::ready(()),
        };
        // Without a thread they are only missing, like the drives.
        let linux = match engine.drives.watch_linux() {
            Ok(systems) => cx.spawn(async move |this, cx| {
                while let Some(systems) = systems.next().await {
                    let update = this.update(cx, |this, cx| {
                        this.sidebar.linux = systems;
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
        let cloud = match engine.places.cloud() {
            Ok(roots) => cx.spawn(async move |this, cx| {
                while let Some(roots) = roots.next().await {
                    let update = this.update(cx, |this, cx| {
                        this.sidebar.cloud = roots;
                        cx.notify();
                    });
                    if update.is_err() {
                        return;
                    }
                }
            }),
            // As with the drives.
            Err(_) => Task::ready(()),
        };
        Self {
            sections: engine.settings.read(Sections::read),
            pins: engine.home.pins(),
            drives: Vec::new(),
            cloud: Vec::new(),
            linux: Vec::new(),
            downloads: engine.shell.downloads(),
            popup: None,
            tree: tree::TreeView::new(cx),
            _drives: drives,
            _linux: linux,
            _pins: pins,
            _cloud: cloud,
        }
    }
}

/// Home can be switched off.
fn has_home(cx: &App) -> bool {
    Backend::engine(cx).settings.read(|settings| settings.show_home)
}

impl MainWindow {
    /// The wide sidebar. `cards` lie above Settings, such as the progress of a copy.
    pub(in crate::window) fn sidebar(
        &self,
        cards: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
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
            // Room for the shadow of the active row, which a scrolling list would cut off.
            .mx(px(-12.))
            .px(px(12.))
            .mt(px(-6.))
            .pt(px(6.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .overflow_y_scroll()
            .children(has_home(cx).then(|| self.place_row("home", "window.home", Place::Home, cx)))
            .children(
                self.sidebar
                    .downloads
                    .clone()
                    .map(|folder| self.place_row("download", "window.downloads", Place::Folder(folder), cx)),
            )
            .child(self.place_row("image", "window.photos", Place::Photos, cx))
            .child(self.place_row("trash", "window.recycle_bin", Place::RecycleBin, cx))
            .children(self.shelf_place(false, cx))
            .children(sections)
            .context_menu(move |menu, _, _| hidden_menu(menu, &state, &this));
        div()
            .w(px(sizes(cx).sidebar))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.))
            .text_size(px(sizes(cx).text))
            .line_height(relative(1.35))
            .child(places)
            .children(cards.into_iter().map(|card| div().flex_none().mb(px(6.)).child(card)))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(px(4.))
                    .child(self.settings_row(cx).flex_1().min_w_0())
                    .child(
                        icon_button("share", "share", t("action.share"))
                            .size(px(36.))
                            .tooltip(with_shortcut(t("action.share"), ActionId::Share, cx))
                            .on_click(cx.listener(|this, _, window, cx| this.run_action(ActionId::Share, window, cx))),
                    )
                    .child(
                        icon_button("help", "help", t("action.show_help"))
                            .size(px(36.))
                            .tooltip(with_shortcut(t("action.show_help"), ActionId::ShowHelp, cx))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.run_action(ActionId::ShowHelp, window, cx)),
                            ),
                    ),
            )
    }

    fn section(&self, shown: Shown, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let rows: Vec<AnyElement> = match shown.section {
            // A title without rows says nothing.
            Section::Pinned if self.sidebar.pins.is_empty() => return Vec::new(),
            Section::Pinned if !shown.is_folded => self.pin_rows(cx),
            Section::Folders if !shown.is_folded => vec![self.tree_rows(cx)],
            Section::Pinned | Section::Folders => Vec::new(),
            Section::Tags | Section::Collections => {
                let kind = if shown.section == Section::Tags { ListKind::Tag } else { ListKind::Collection };
                let all = tools::now(cx);
                all.lists.iter().filter(|list| list.kind == kind).map(|list| self.list_row(list, cx)).collect()
            }
            Section::Drives => self.drive_rows(cx),
            // Never empty, because its last row adds a server.
            Section::Elsewhere => self.elsewhere_rows(cx),
        };
        if rows.is_empty() && shown.section != Section::Pinned {
            return Vec::new();
        }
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
            .group("section")
            .mt(px(13.))
            .flex_none()
            // With the line of the focus: 12 at the sides and 5 above and below.
            .px(px(11.))
            .py(px(4.))
            .rounded(px(10.))
            .cursor_pointer()
            .text_size(px(sizes(cx).text - 1.))
            .font_weight(gpui::FontWeight(600.))
            .text_color(colors.muted)
            .hover(|title| title.text_color(colors.text))
            .child(div().flex_1().child(title))
            // An open section shows that it can be folded only at the pointer.
            .child(if shown.is_folded {
                icon("chevron-right", px(14.)).text_color(colors.muted)
            } else {
                icon("chevron-down", px(14.))
                    .text_color(gpui::transparent_black())
                    .group_hover("section", |icon| icon.text_color(colors.muted))
            })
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

    pub(in crate::window) fn change_sections(
        &mut self,
        change: impl FnOnce(&mut Sections),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        change(&mut self.sidebar.sections);
        self.follow_tree(cx);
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
