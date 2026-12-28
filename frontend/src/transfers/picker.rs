//! Copy to and Move to: the folders used most, and all others by a few letters.

use std::{collections::HashSet, path::Path, rc::Rc};

use backend_core::{
    items::ItemPath,
    navigation::{List, read_typed},
    operations::{is_inside, is_same},
    search::Words,
};
use backend_engine::{
    drives::Found,
    home::HomeEvent,
    places::{Offered, Places},
};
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
/// As many of one folder. More letters lead to the others.
const NEAR: usize = 20;

fn row_height(cx: &App) -> gpui::Pixels {
    letters(ROW, cx)
}

/// Whether the items can go into this folder.
type Fits = Rc<dyn Fn(&ItemPath) -> bool>;
/// Hears the chosen folder.
type Chosen = Rc<dyn Fn(ItemPath, &mut Window, &mut App)>;

pub struct Picker {
    title: SharedString,
    input: Entity<InputState>,
    _typed: Subscription,
    chosen: Chosen,
    fits: Fits,
    often: Vec<ItemPath>,
    /// The folder of the items and the one above it.
    near: Vec<ItemPath>,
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
        let near = items[0].ancestors().skip(1).take(2).map(ItemPath::from).collect();
        let own = items.clone();
        let fits: Fits = Rc::new(move |to| {
            !own.iter().any(|item| is_inside(to, item) || moving && item.parent().is_some_and(|from| is_same(to, from)))
        });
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
        let picker = cx.new(|cx| Picker::new(title.clone(), near, fits, chosen, window, cx));
        let input = picker.read(cx).input.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            sheet(dialog, WIDTH, 0., title.clone(), picker.clone(), cx).margin_top(px(TOP))
        });
        input.update(cx, |input, cx| input.focus(window, cx));
    }
}

impl Picker {
    fn new(
        title: SharedString,
        near: Vec<ItemPath>,
        fits: Fits,
        chosen: Chosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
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
                    let folders = page.folders.into_iter().map(|folder| folder.path).collect();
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
            fits,
            often: Vec::new(),
            near,
            found: None,
            selected: 0,
            _often: often,
            search: None,
        }
    }

    fn show_often(&mut self, mut folders: Vec<ItemPath>, cx: &mut Context<Self>) {
        folders.retain(|folder| (self.fits)(folder));
        folders.truncate(OFTEN);
        self.often = folders;
        cx.notify();
    }

    /// Finds what was typed: a path, also a part of one, or letters of a name. Folders nearby come first.
    fn look(&mut self, cx: &mut Context<Self>) {
        (self.found, self.selected, self.search) = (None, 0, None);
        cx.notify();
        let text = self.input.read(cx).value().trim().trim_matches('"').to_owned();
        if text.is_empty() {
            return;
        }
        let engine = Backend::engine(cx);
        let is_path = text.contains(['\\', '/']);
        let (lists, letters) = if is_path {
            let typed = read_typed(&text, None, &Places::variable);
            typed.map(|typed| (vec![typed.list], typed.start)).unwrap_or_default()
        } else {
            (self.near.iter().cloned().map(List::Folders).collect(), text.to_lowercase())
        };
        let show_hidden = engine.settings.read(|settings| settings.show_hidden);
        let offers: Vec<_> =
            lists.into_iter().filter_map(|list| engine.places.suggest(list, show_hidden).ok()).collect();
        // The list leaves out what is hidden, but a whole path leads there.
        let whole = is_path.then(|| engine.drives.look(vec![text.replace('/', "\\").into()]).ok()).flatten();
        let words = if is_path { None } else { Words::parse(&text) };
        let others = words.and_then(|words| engine.search.folders(words).ok());
        let can_take = self.fits.clone();
        self.search = Some(cx.spawn(async move |this, cx| {
            let mut near = Vec::new();
            if let Some(whole) = whole
                && let Some((path, Found::Folder)) = whole.next().await
            {
                near.push(path);
            }
            for offers in offers {
                let fits = |offered: &Offered| {
                    let name = offered.name.to_lowercase();
                    offered.is_folder && if is_path { name.starts_with(&letters) } else { name.contains(&letters) }
                };
                let offered = offers.next().await.unwrap_or_default().into_iter().filter(fits).take(NEAR);
                // Without the line at the end, which is there to go on typing.
                near.extend(offered.map(|offered| Path::new(&offered.text).components().collect::<ItemPath>()));
            }
            let mut seen = HashSet::new();
            near.retain(|path| path.is_absolute() && can_take(path) && seen.insert(path.clone()));
            // The dialog may be closed by now.
            if this.update(cx, |this, cx| this.show_near(&near, others.is_none(), cx)).is_err() {
                return;
            }
            let Some(others) = others else { return };
            while let Some(folders) = others.next().await {
                let folders = folders.into_iter().filter(|folder| can_take(folder) && !seen.contains(folder));
                let all = near.iter().cloned().chain(folders).collect();
                if this.update(cx, |this, cx| this.show_found(all, cx)).is_err() {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| this.show_near(&near, true, cx));
        }));
    }

    /// Shows the folders nearby until there is more. None are shown as "nothing found" only when all is `done`.
    fn show_near(&mut self, near: &[ItemPath], done: bool, cx: &mut Context<Self>) {
        if self.found.is_none() && (done || !near.is_empty()) {
            self.show_found(near.to_vec(), cx);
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
            .h(row_height(cx))
            .w_full()
            .flex_none()
            .gap(px(12.))
            .px(px(14.))
            .rounded(px(12.))
            .cursor_pointer()
            .when(at == self.selected, |row| row.bg(colors.selected))
            .child(folder(px(26.), cx))
            .child(
                div().flex_1().min_w_0().child(div().truncate().font_weight(FontWeight(560.)).child(name)).child(
                    div()
                        .truncate()
                        .text_ellipsis_start()
                        .text_size(px(sizes(cx).text - 2.))
                        .text_color(colors.muted)
                        .child(place),
                ),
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
                div().px(px(12.)).pb(px(12.)).child(
                    div()
                        .id("transfers-pick-list")
                        .role(Role::ListBox)
                        .aria_label(self.title.clone())
                        .w_full()
                        .h(row_height(cx) * ROWS)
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
