//! What the preview can show, and what each of them does with keys, buttons and the size of the window.

use std::path::Path;

use backend_core::{items::ItemPath, preview::Encoding};
use backend_engine::media::{self, is_viewed};
use gpui::{AnyElement, App, ClipboardItem, Context, Entity, Window, prelude::*};
use gpui_component::button::Button;

use super::{
    Preview, Shown,
    archive::ArchiveView,
    folder::FolderLook,
    is_page, is_shown_as_picture,
    model::ModelView,
    pages::PagesView,
    panel::Kind,
    password::PasswordView,
    picture::PictureView,
    player::{PlayerView, clock},
    sizes::SizesView,
    table::TableView,
    text::TextView,
    tree::{self, TreeView},
    written::WrittenView,
};
use crate::ui::{
    controls::icon_button,
    text::{number, size, t, t_with},
};

pub enum Content {
    Opening,
    Picture(Entity<PictureView>),
    Text(Entity<TextView>),
    Archive(Entity<ArchiveView>),
    Pages(Entity<PagesView>),
    Sizes(Entity<SizesView>),
    Model(Entity<ModelView>),
    Player(Entity<PlayerView>),
    Written(Entity<WrittenView>),
    Table(Entity<TableView>),
    Tree(Entity<TreeView>),
    Password(Entity<PasswordView>),
    /// What it holds with everything inside.
    Folder(Entity<FolderLook>),
    Problem(&'static str),
}

impl Shown {
    /// By its name until it is open, so that the panel does not change its size later.
    pub fn kind(&self) -> Kind {
        match self.content {
            _ if self.closer.other.is_some() => Kind::Text,
            Content::Picture(_) | Content::Sizes(_) => Kind::Picture,
            Content::Pages(_) | Content::Model(_) | Content::Player(_) | Content::Password(_) => Kind::Wide,
            Content::Text(_) | Content::Archive(_) | Content::Folder(_) => Kind::Text,
            Content::Written(_) | Content::Table(_) | Content::Tree(_) => Kind::Text,
            Content::Opening | Content::Problem(_) => usual_kind(&self.path),
        }
    }
}

fn usual_kind(path: &Path) -> Kind {
    match () {
        () if is_shown_as_picture(path) || is_page(path) => Kind::Picture,
        () if is_viewed(path) => Kind::Wide,
        () => Kind::Text,
    }
}

impl Preview {
    /// Makes the view for a file that is open. `None` for what is no file.
    pub(super) fn view(
        &mut self,
        file: media::Preview,
        path: &ItemPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Content> {
        let (run, focus) = (self.run.clone(), self.focus.clone());
        Some(match file {
            media::Preview::Text(text, rows) => {
                let view = cx.new(|cx| TextView::new(text, rows, window, cx));
                self.follow(&view, |view| view.problem(), cx);
                Content::Text(view)
            }
            media::Preview::Pages(pages) => {
                let view = cx.new(|cx| PagesView::new(pages, run, focus, window, cx));
                self.follow(&view, |_| None, cx);
                Content::Pages(view)
            }
            media::Preview::Model(model) => {
                let view = cx.new(|cx| ModelView::new(model, cx));
                self.follow(&view, ModelView::problem, cx);
                Content::Model(view)
            }
            media::Preview::Media(media) => {
                let volume = self.volume.clone();
                let view = cx.new(|cx| PlayerView::new(media, volume, window, cx));
                self.follow(&view, PlayerView::problem, cx);
                Content::Player(view)
            }
            media::Preview::Sizes(pictures) => Content::Sizes(cx.new(|cx| SizesView::new(pictures, cx))),
            media::Preview::Written(text) => Content::Written(cx.new(|cx| WrittenView::new(path, text, run, cx))),
            media::Preview::Table(table) => Content::Table(cx.new(|cx| TableView::new(table, window, cx))),
            media::Preview::Tree(lines) => Content::Tree(cx.new(|_| TreeView::new(lines))),
            _ => return None,
        })
    }

    /// The header shows what the view knows, and a file can become unreadable while it is shown.
    fn follow<V: 'static>(
        &self,
        view: &Entity<V>,
        problem: impl Fn(&V) -> Option<&'static str> + 'static,
        cx: &mut Context<Self>,
    ) {
        cx.observe(view, move |this, view, cx| {
            if let Some(code) = problem(view.read(cx)) {
                this.fail(code, cx);
            }
            cx.notify();
        })
        .detach();
    }
}

impl Content {
    pub fn draw(&self) -> Option<AnyElement> {
        Some(match self {
            Self::Opening | Self::Problem(_) => return None,
            Self::Picture(view) => view.clone().into_any_element(),
            Self::Text(view) => view.clone().into_any_element(),
            Self::Archive(view) => view.clone().into_any_element(),
            Self::Pages(view) => view.clone().into_any_element(),
            Self::Sizes(view) => view.clone().into_any_element(),
            Self::Model(view) => view.clone().into_any_element(),
            Self::Player(view) => view.clone().into_any_element(),
            Self::Written(view) => view.clone().into_any_element(),
            Self::Table(view) => view.clone().into_any_element(),
            Self::Tree(view) => view.clone().into_any_element(),
            Self::Password(view) => view.clone().into_any_element(),
            Self::Folder(view) => view.clone().into_any_element(),
        })
    }

    /// The window has another size now.
    pub fn resize(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Text(view) => view.update(cx, |view, cx| view.resize(window, cx)),
            Self::Pages(view) => view.update(cx, |view, cx| view.resize(window, cx)),
            Self::Player(view) => view.update(cx, |view, _| view.resize(window)),
            _ => {}
        }
    }

    /// Returns whether the key did something here.
    pub fn key(&self, key: &str, window: &mut Window, cx: &mut App) -> bool {
        match self {
            Self::Picture(view) => view.update(cx, |view, cx| view.key(key, window, cx)),
            Self::Text(view) => view.update(cx, |view, cx| view.key(key, cx)),
            Self::Archive(view) => view.update(cx, |view, cx| view.key(key, cx)),
            Self::Pages(view) => view.update(cx, |view, cx| view.key(key, window, cx)),
            Self::Sizes(view) => view.update(cx, |view, cx| view.key(key, cx)),
            Self::Model(view) => view.update(cx, |view, cx| view.key(key, window, cx)),
            Self::Player(view) => view.update(cx, |view, cx| view.key(key, window, cx)),
            Self::Written(view) => view.update(cx, |view, cx| view.key(key, cx)),
            Self::Table(view) => view.update(cx, |view, cx| view.key(key, window, cx)),
            Self::Tree(view) => view.update(cx, |view, cx| view.key(key, cx)),
            Self::Folder(view) => view.update(cx, |view, cx| view.key(key, cx)),
            Self::Opening | Self::Password(_) | Self::Problem(_) => false,
        }
    }

    /// The same for a key with Ctrl.
    pub fn control(&self, key: &str, window: &mut Window, cx: &mut App) -> bool {
        let chosen = match self {
            Self::Pages(view) => return view.update(cx, |view, cx| view.control(key, window, cx)),
            Self::Table(view) if key == "c" => view.read(cx).current(cx),
            Self::Tree(view) if key == "c" => view.read(cx).current(),
            _ => None,
        };
        let has_some = chosen.is_some();
        if let Some(text) = chosen {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        has_some
    }

    /// All of it as text, if it is all here.
    fn all(&self, cx: &App) -> Option<String> {
        match self {
            Self::Text(view) => Some(view.read(cx)).filter(|view| view.is_whole()).map(TextView::all),
            Self::Written(view) => Some(view.read(cx).all()),
            Self::Table(view) => Some(view.read(cx).all(cx)),
            Self::Tree(view) => Some(view.read(cx).all()),
            _ => None,
        }
    }

    fn has_all(&self, cx: &App) -> bool {
        match self {
            Self::Text(view) => view.read(cx).is_whole(),
            Self::Written(_) | Self::Table(_) | Self::Tree(_) => true,
            _ => false,
        }
    }

    /// Its own buttons in the header.
    pub fn buttons(&self, cx: &mut Context<Preview>) -> Vec<Button> {
        match self {
            Self::Picture(view) => {
                let view = view.clone();
                let turn = icon_button("preview-rotate", "rotate", t("preview.rotate"));
                vec![turn.on_click(move |_, window, cx| view.update(cx, |view, cx| view.rotate(window, cx)))]
            }
            Self::Pages(view) => {
                let mut buttons = Vec::new();
                if view.read(cx).has_selection() {
                    let view = view.clone();
                    let copy = icon_button("preview-copy", "copy", t("preview.copy_selected"))
                        .debug_selector(|| "preview-copy".into());
                    buttons.push(copy.on_click(move |_, window, cx| view.update(cx, |view, cx| view.copy(window, cx))));
                }
                let view = view.clone();
                let find = icon_button("preview-search", "search", t("preview.find"))
                    .debug_selector(|| "preview-search".into());
                buttons
                    .push(find.on_click(move |_, window, cx| view.update(cx, |view, cx| view.open_find(window, cx))));
                buttons
            }
            _ if self.has_all(cx) => {
                let copy = icon_button("preview-copy", "copy", t("preview.copy_all"));
                vec![copy.on_click(cx.listener(|this, _, _, cx| {
                    if let Some(text) = this.shown.as_ref().and_then(|shown| shown.content.all(cx)) {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    }
                }))]
            }
            _ => Vec::new(),
        }
    }

    /// Such as "4 KB, 11 lines" or "Page 3 of 12". Pictures have theirs from elsewhere.
    pub fn facts(&self, cx: &App) -> Vec<String> {
        match self {
            Self::Text(view) => {
                let view = view.read(cx);
                let mut facts = vec![size(view.bytes())];
                facts.extend(view.lines().map(|lines| match lines {
                    1 => t("preview.one_line").into(),
                    lines => t_with("preview.lines", number(lines as usize)),
                }));
                // Nearly every file is UTF-8, so only the others say it.
                match view.encoding() {
                    Encoding::Utf8 => {}
                    Encoding::Utf16Le | Encoding::Utf16Be => facts.push(t("preview.utf16").into()),
                    Encoding::Windows1252 => facts.push(t("preview.windows_1252").into()),
                }
                facts
            }
            Self::Archive(view) => vec![view.read(cx).listing.facts()],
            Self::Pages(view) => {
                let (page, count) = view.read(cx).place();
                vec![page_of(page, count)]
            }
            Self::Sizes(view) => vec![match view.read(cx).count() {
                1 => t("preview.one_size").into(),
                count => t_with("preview.size_count", number(count)),
            }],
            Self::Model(view) => vec![t_with("preview.triangles", number(view.read(cx).triangles() as usize))],
            Self::Player(view) => {
                let (picture, seconds) = view.read(cx).facts();
                let picture = picture.map(|(width, height)| format!("{width} x {height}"));
                picture.into_iter().chain(seconds.map(clock)).collect()
            }
            Self::Written(view) => vec![view.read(cx).facts()],
            Self::Table(view) => view.read(cx).facts(cx),
            Self::Tree(view) => vec![tree::values(view.read(cx).values())],
            Self::Folder(view) => vec![view.read(cx).words()],
            Self::Opening | Self::Picture(_) | Self::Password(_) | Self::Problem(_) => Vec::new(),
        }
    }
}

/// Such as "Page 3 of 12". `page` counts from 0.
pub fn page_of(page: usize, count: usize) -> String {
    t("preview.page_of").replacen("{}", &number(page + 1), 1).replacen("{}", &number(count), 1)
}
