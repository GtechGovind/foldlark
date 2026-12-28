//! Copy to and Move to: the folders used most, and all others by a few letters.

use std::rc::Rc;

use backend_core::{items::ItemPath, search::Words};
use backend_engine::{drives::Found, home::HomeEvent};
use gpui::{
    App, AppContext, Context, Entity, FontWeight, IntoElement, Render, Role, SharedString, Subscription, Window, div,
    prelude::*, px,
};
use gpui_component::{
    WindowExt,
    input::{Enter, Input, InputEvent, InputState, MoveDown, MoveUp},
    live_region::LiveRegion,
    scroll::ScrollableElement,
};

use super::{
    Transfers,
    parts::{sheet, text},
    words,
};
use crate::{
    app::{Backend, FileWork},
    ui::{
        controls::{field, pressable},
        icons::folder,
        text::{t, t_with},
        theme::{colors, letters, sizes},
    },
};

const WIDTH: f32 = 560.;
const TOP: f32 = 110.;
const ROW: f32 = 48.;
/// Rows in sight. The others are reached by scrolling.
const ROWS: f32 = 7.;
/// Folders shown before anything is typed.
const OFTEN: usize = 12;

/// Hears the chosen folder.
type Chosen = Rc<dyn Fn(ItemPath, &mut Window, &mut App)>;

pub struct Picker {
    title: SharedString,
    input: Entity<InputState>,
    _typed: Subscription,
    chosen: Chosen,
    often: Vec<ItemPath>,
    /// What fits the letters. `None` until the first answer.
    found: Option<Vec<ItemPath>>,
    selected: usize,
    // Dropping one stops its work, so an old answer never arrives.
    _often: Option<gpui::Task<()>>,
    search: Option<gpui::Task<()>>,
}

impl Transfers {
    /// Asks for a folder, then copies or moves `items` there.
    pub fn pick(&mut self, items: Vec<ItemPath>, moving: bool, window: &mut Window, cx: &mut Context<Self>) {
        if items.is_empty() {
            return;
        }
        let key = if moving { "transfers.pick.move" } else { "transfers.pick.copy" };
        let title: SharedString = t_with(key, words::some(&items)).into();
        let this = cx.weak_entity();
        let chosen: Chosen = Rc::new(move |to: ItemPath, window: &mut Window, cx: &mut App| {
            window.close_dialog(cx);
            // It is offered first next time.
            Backend::engine(cx).home.opened(&to, true);
            let items = items.clone();
            let work = if moving { FileWork::Move { items, to } } else { FileWork::Copy { items, to } };
            // The window may be closing.
            let _ = this.update(cx, |this, cx| this.start(work, window, cx));
        });
        let picker = cx.new(|cx| Picker::new(title.clone(), chosen, window, cx));
        let input = picker.read(cx).input.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            sheet(dialog, WIDTH, 0., title.clone(), picker.clone(), cx).margin_top(px(TOP))
        });
        input.update(cx, |input, cx| input.focus(window, cx));
    }
}

impl Picker {
    fn new(title: SharedString, chosen: Chosen, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("transfers.pick.placeholder")));
        let typed = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.look(cx);
            }
        });
        let often = Backend::engine(cx).home.page().ok().map(|job| {
            cx.spawn(async move |this, cx| {
                while let Some(event) = job.next().await {
                    let HomeEvent::Page(page) = event else { continue };
                    let folders = page.folders.into_iter().take(OFTEN).map(|folder| folder.path).collect();
                    // The dialog may be closed by now. The same goes for the search below.
                    if this.update(cx, |this: &mut Self, cx| this.show_often(folders, cx)).is_err() {
                        return;
                    }
                }
            })
        });
        Self {
            title,
            input,
            _typed: typed,
            chosen,
            often: Vec::new(),
            found: None,
            selected: 0,
            _often: often,
            search: None,
        }
    }

    fn show_often(&mut self, folders: Vec<ItemPath>, cx: &mut Context<Self>) {
        self.often = folders;
        cx.notify();
    }

    /// Finds what was typed: a whole path, or letters of a name.
    fn look(&mut self, cx: &mut Context<Self>) {
        (self.found, self.selected, self.search) = (None, 0, None);
        cx.notify();
        let text = self.input.read(cx).value().trim().trim_matches('"').to_owned();
        let engine = Backend::engine(cx);
        if text.contains(['\\', '/']) {
            let Ok(job) = engine.drives.look(vec![text.replace('/', "\\").into()]) else { return };
            self.search = Some(cx.spawn(async move |this, cx| {
                while let Some((path, found)) = job.next().await {
                    let folder = (found == Found::Folder && path.is_absolute()).then_some(path);
                    let _ = this.update(cx, |this, cx| this.show_found(folder.into_iter().collect(), cx));
                }
            }));
        } else if let Some(words) = Words::parse(&text)
            && let Ok(job) = engine.search.folders(words)
        {
            self.search = Some(cx.spawn(async move |this, cx| {
                while let Some(folders) = job.next().await {
                    if this.update(cx, |this, cx| this.show_found(folders, cx)).is_err() {
                        return;
                    }
                }
                let _ = this.update(cx, |this, cx| {
                    // Nothing was sent when nothing was found.
                    this.found.get_or_insert_default();
                    cx.notify();
                });
            }));
        }
    }

    fn show_found(&mut self, folders: Vec<ItemPath>, cx: &mut Context<Self>) {
        self.selected = self.selected.min(folders.len().saturating_sub(1));
        self.found = Some(folders);
        cx.notify();
    }

    fn is_typed(&self, cx: &App) -> bool {
        !self.input.read(cx).value().trim().is_empty()
    }

    fn shown(&self, cx: &App) -> &[ItemPath] {
        if self.is_typed(cx) { self.found.as_deref().unwrap_or_default() } else { &self.often }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let last = self.shown(cx).len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(by).min(last);
        cx.notify();
    }

    fn choose(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.shown(cx).get(at).cloned() else { return };
        let chosen = self.chosen.clone();
        // Later, because choosing closes this dialog.
        window.defer(cx, move |window, cx| chosen(folder, window, cx));
    }

    fn draw_folder(&self, at: usize, path: &ItemPath, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let place = path.parent().map(|parent| parent.display().to_string()).unwrap_or_default();
        let name = words::name(path);
        pressable(("transfers-pick", at), format!("{name}, {place}"), cx)
            .debug_selector(move || format!("transfers-pick-{at}"))
            .role(Role::ListBoxOption)
            .aria_selected(at == self.selected)
            .h(px(ROW))
            .w_full()
            .flex_none()
            .gap(px(12.))
            .px(px(14.))
            .rounded(px(12.))
            .cursor_pointer()
            .when(at == self.selected, |row| row.bg(colors.selected))
            .child(folder(px(26.), cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight(560.)).child(name))
                    .child(div().truncate().text_size(px(sizes(cx).text - 2.)).text_color(colors.muted).child(place)),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.choose(at, window, cx)))
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let folders = self.shown(cx);
        let nothing = folders.is_empty().then(|| {
            t(match (self.is_typed(cx), &self.found) {
                (true, None) => "transfers.pick.looking",
                (true, Some(_)) => "transfers.pick.nothing",
                (false, _) => "transfers.pick.type",
            })
        });
        let selected = folders.get(self.selected).map(|path| words::name(path)).unwrap_or_default();
        let rows: Vec<_> = folders.iter().enumerate().map(|(at, path)| self.draw_folder(at, path, cx)).collect();
        div()
            .debug_selector(|| "transfers-picker".into())
            .flex()
            .flex_col()
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.step(-1, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.step(1, cx)))
            .capture_action(cx.listener(|this, _: &Enter, window, cx| {
                cx.stop_propagation();
                this.choose(this.selected, window, cx);
            }))
            .child(
                div()
                    .px(px(26.))
                    .pt(px(22.))
                    .pb(px(12.))
                    .text_size(letters(18., cx))
                    .font_weight(FontWeight(680.))
                    .child(self.title.clone()),
            )
            .child(div().px(px(20.)).pb(px(10.)).child(field(&self.input, Input::new(&self.input).cleanable(true), cx)))
            .child(
                div().h(px(ROWS * ROW)).px(px(12.)).pb(px(12.)).child(
                    div()
                        .id("transfers-pick-list")
                        .role(Role::ListBox)
                        .aria_label(self.title.clone())
                        .size_full()
                        .flex()
                        .flex_col()
                        .children(rows)
                        .children(
                            nothing
                                .map(|words| text("transfers-pick-nothing", words).p(px(14.)).text_color(colors.muted)),
                        )
                        .overflow_y_scrollbar(),
                ),
            )
            // The text box keeps the keyboard, so a screen reader is told which folder is selected.
            .child(LiveRegion::new("transfers-picked", selected).absolute().size_0().overflow_hidden())
    }
}
