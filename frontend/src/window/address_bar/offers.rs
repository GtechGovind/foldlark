//! What fits the typed text, in a list below the box and over the files.

use backend_core::{
    items::ItemPath,
    navigation::{List, Typed, fits, pieces, read_typed},
    settings::Terminal,
};
use backend_engine::places::{Offered, Places};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Role,
    StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder, px,
};

use super::Typing;
use crate::{
    app::Backend,
    ui::{
        icons::{folder, icon},
        text::t,
        theme::{colors, letters, small_shadow},
        touch,
    },
    window::{MainWindow, words},
};

/// More than this and typing one more letter is faster than reading.
const MOST: usize = 8;

#[derive(Default)]
pub(super) struct Offers {
    /// Where `all` is from, so that it is read once.
    of: Option<List>,
    all: Vec<Offered>,
    visited: Vec<ItemPath>,
    pub chosen: Option<usize>,
    /// A path that was copied elsewhere. Gone with the first typed letter.
    pub copied: Option<ItemPath>,
    /// Looks at the clipboard once each time the box opens.
    pub copying: Option<Task<()>>,
    reading: Option<Task<()>>,
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Terminal(Terminal),
    Name(Offered),
    Visited(ItemPath),
    Copied(ItemPath),
}

impl Row {
    /// What Tab writes in the box.
    pub fn text(&self) -> String {
        match self {
            Self::Terminal(Terminal::CommandPrompt) => "cmd".into(),
            Self::Terminal(Terminal::PowerShell) => "powershell".into(),
            Self::Terminal(Terminal::Automatic) => "wt".into(),
            Self::Terminal(Terminal::Linux) => "wsl".into(),
            Self::Name(offered) => offered.text.clone(),
            // It may be a file, which has nothing behind it.
            Self::Copied(path) => path.to_string_lossy().into_owned(),
            Self::Visited(folder) => format!(r"{}\", folder.to_string_lossy().trim_end_matches('\\')),
        }
    }
}

impl MainWindow {
    fn typed(&self, cx: &Context<Self>) -> Option<Typed> {
        read_typed(&self.address.input.read(cx).value(), self.open_folder().as_deref(), &Places::variable)
    }

    /// Reads the list that fits the text, unless it is the one that was read last. A list that comes too late is
    /// dropped with its task, so typing never waits.
    pub(super) fn suggest(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let offers = &mut self.address.offers;
        (offers.chosen, offers.copied, offers.copying) = (None, None, None);
        if self.address.typing() == Some(Typing::Visited) {
            return;
        }
        let list = self.typed(cx).map(|typed| typed.list);
        if self.address.offers.of == list {
            return;
        }
        self.address.offers = Offers { of: list.clone(), ..Offers::default() };
        let engine = Backend::engine(cx);
        let show_hidden = engine.settings.read(|settings| settings.show_hidden);
        let Some(Ok(load)) = list.map(|list| engine.places.suggest(list, show_hidden)) else { return };
        self.address.offers.reading = Some(cx.spawn(async move |this, cx| {
            let Some(all) = load.next().await else { return };
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| {
                this.address.offers.all = all;
                cx.notify();
            });
        }));
    }

    pub(super) fn read_visited(&mut self, cx: &mut Context<Self>) {
        let Ok(load) = Backend::engine(cx).places.visited() else { return };
        self.address.offers.reading = Some(cx.spawn(async move |this, cx| {
            let Some(visited) = load.next().await else { return };
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| {
                this.address.offers.visited = visited;
                cx.notify();
            });
        }));
    }

    /// The lines for what is typed now, the best first.
    pub(super) fn offered(&self, cx: &Context<Self>) -> Vec<Row> {
        let offers = &self.address.offers;
        match self.address.typing() {
            None => Vec::new(),
            Some(Typing::Visited) => {
                let pieces = pieces(&self.address.input.read(cx).value());
                let here = self.open_folder();
                let visited = offers.visited.iter().filter(|folder| fits(folder, &pieces));
                visited.filter(|folder| here.as_ref() != Some(folder)).take(MOST).cloned().map(Row::Visited).collect()
            }
            Some(Typing::Path) => {
                if let Some(copied) = &offers.copied {
                    return vec![Row::Copied(copied.clone())];
                }
                let text = self.address.input.read(cx).value();
                // It needs a folder to open in.
                let terminal = Terminal::named(&text).filter(|_| self.folder_on_disk(cx).is_some()).map(Row::Terminal);
                let Some(Typed { list, start }) = self.typed(cx) else { return Vec::new() };
                let fits = |offered: &&Offered| {
                    let name = offered.name.to_lowercase();
                    name.starts_with(&start) && (name != start || matches!(list, List::Here(_)))
                };
                let names = offers.all.iter().filter(fits).cloned().map(Row::Name);
                terminal.into_iter().chain(names).take(MOST).collect()
            }
        }
    }

    pub(super) fn choose_offer(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        match row {
            Row::Terminal(terminal) => {
                let Some(folder) = self.folder_on_disk(cx) else { return };
                let opened = Backend::engine(cx).shell.open_terminal(folder, false, terminal);
                self.tell_failures(opened, words::no_terminal, window, cx);
                self.stop_typing(window, cx);
            }
            Row::Name(offered) => self.go_to_typed(offered.text, window, cx),
            Row::Visited(folder) | Row::Copied(folder) => {
                self.go_to_typed(folder.to_string_lossy().into_owned(), window, cx)
            }
        }
    }

    pub(in crate::window) fn suggestions(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shown = self.offered(cx);
        if shown.is_empty() {
            return None;
        }
        let colors = colors(cx);
        let is_visited = self.address.typing() == Some(Typing::Visited);
        // Enter takes the first of the visited folders, so that one is marked.
        let marked = self.address.offers.chosen.or((is_visited).then_some(0));
        let rows = shown.into_iter().enumerate().map(|(at, row)| {
            let is_chosen = marked == Some(at);
            let (name, detail) = self.offer_words(&row);
            let picture = match &row {
                Row::Terminal(_) => icon("terminal", px(20.)).text_color(colors.muted).into_any_element(),
                Row::Copied(_) => icon("paste", px(20.)).text_color(colors.muted).into_any_element(),
                Row::Name(offered) if !offered.is_folder => {
                    icon("file", px(20.)).text_color(colors.muted).into_any_element()
                }
                _ => folder(px(20.), cx).into_any_element(),
            };
            div()
                .id(("suggestion", at))
                .debug_selector(move || format!("suggestion-{at}"))
                .role(Role::ListBoxOption)
                .aria_label(if detail.is_empty() { name.clone() } else { format!("{name}, {detail}") })
                .aria_selected(is_chosen)
                .h(px(touch::target(36.)))
                .flex()
                .items_center()
                .gap(px(13.))
                .px(px(12.))
                .rounded(px(10.))
                .font_weight(FontWeight(500.))
                .map(|row| if is_chosen { row.bg(colors.selected) } else { row.hover(|row| row.bg(colors.raised)) })
                .child(picture)
                .child(match &row {
                    // The place counts here, and both ends of it say more than the middle.
                    Row::Copied(_) => div().flex_1().min_w_0().truncate().text_ellipsis_middle().child(name),
                    _ => div().flex_none().max_w(px(300.)).truncate().child(name),
                })
                .child(div().min_w_0().truncate().text_size(letters(12.5, cx)).text_color(colors.muted).child(detail))
                // Before the click outside the box ends the typing.
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.choose_offer(row.clone(), window, cx);
                    }),
                )
        });
        Some(
            div()
                .id("suggestions")
                .role(Role::ListBox)
                .aria_label(t("window.address.suggestions"))
                .occlude()
                .absolute()
                .left(px(14.))
                .top(px(58.))
                .w(px(520.))
                .max_w_full()
                .p(px(8.))
                .rounded(px(16.))
                .bg(colors.panel)
                .shadow(small_shadow(cx))
                .children(rows)
                .into_any_element(),
        )
    }

    /// The name, and where a visited folder is.
    fn offer_words(&self, row: &Row) -> (String, String) {
        match row {
            Row::Terminal(terminal) => {
                let name = match terminal {
                    Terminal::CommandPrompt => "window.address.open_cmd",
                    Terminal::PowerShell => "window.address.open_powershell",
                    Terminal::Automatic => "window.address.open_terminal",
                    Terminal::Linux => "window.address.open_linux",
                };
                (t(name).into(), String::new())
            }
            Row::Name(offered) => (offered.name.clone(), String::new()),
            Row::Copied(path) => (path.display().to_string(), t("window.address.copied").into()),
            Row::Visited(path) => {
                let above = path.parent().map(|above| above.to_string_lossy().into_owned());
                (words::folder_name(path, &self.sidebar.drives), above.unwrap_or_default())
            }
        }
    }
}
