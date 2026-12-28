//! What Git says about the folder: its branch, and a mark on each item that differs from the last commit.
//!
//! Each mark has its own shape and its own words, so nobody must tell colours apart.

use backend_core::navigation::Place;
use backend_engine::git::{Found, GitEvent, State};
use gpui::{
    Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Task, div, px,
};
use gpui_component::tooltip::Tooltip;

use super::FolderView;
use crate::{
    app::Backend,
    ui::{
        icons::icon,
        text::{number, t, t_with},
        theme::Colors,
    },
};

pub(super) const MARK: f32 = 14.;

/// Belongs to the folder that is shown.
#[derive(Default)]
pub struct Git {
    news: Option<GitEvent>,
    /// `None` while the folder is not on screen. Dropping it cancels the work.
    reader: Option<Task<()>>,
    is_hidden: bool,
}

/// What the head of the sheet says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    /// The branch, or the start of the commit's name.
    pub name: SharedString,
    /// All of it in words.
    pub words: SharedString,
    /// Such as "2 deleted", which no row can show.
    pub gone: Option<SharedString>,
}

impl FolderView {
    /// Forgets the old folder and begins with the one that is shown now.
    pub(super) fn follow_git(&mut self, cx: &mut Context<Self>) {
        self.git.news = None;
        self.git.reader = None;
        self.go_on_with_git(cx);
    }

    /// Only a folder on screen is compared, and what is known of another one stays.
    pub fn set_hidden(&mut self, is_hidden: bool, cx: &mut Context<Self>) {
        self.git.is_hidden = is_hidden;
        self.go_on_with_git(cx);
    }

    /// Starts, goes on or stops, as the settings and the screen want it.
    pub(super) fn go_on_with_git(&mut self, cx: &mut Context<Self>) {
        let Place::Folder(folder) = &self.place else { return };
        if !self.seen.show_git {
            self.git.news = None;
        }
        if !self.seen.show_git || self.git.is_hidden {
            self.git.reader = None;
            return;
        }
        if self.git.reader.is_some() {
            return;
        }
        // Without a thread for it, there are only no marks.
        let Ok(running) = Backend::engine(cx).git.watch(folder.clone()) else { return };
        self.git.reader = Some(cx.spawn(async move |this, cx| {
            while let Some(news) = running.next().await {
                if this.update(cx, |this, cx| this.git_news(news, cx)).is_err() {
                    break;
                }
            }
        }));
    }

    pub(super) fn git_news(&mut self, news: GitEvent, cx: &mut Context<Self>) {
        // The whole picture of before is better than the beginning of a new one.
        let is_beginning = matches!(&news, GitEvent::Found(found) if !found.is_complete);
        let was_whole = matches!(&self.git.news, Some(GitEvent::Found(found)) if found.is_complete);
        if !(is_beginning && was_whole) && self.git.news.as_ref() != Some(&news) {
            self.git.news = Some(news);
            cx.notify();
        }
    }

    fn compared(&self) -> Option<&Found> {
        match &self.git.news {
            Some(GitEvent::Found(found)) => Some(found),
            _ => None,
        }
    }

    /// `None` outside of a repository.
    pub fn branch(&self) -> Option<Branch> {
        if self.git.news == Some(GitEvent::Unreadable) {
            let words = t("files.git.unreadable");
            return Some(Branch { name: t("files.git.unreadable.short").into(), words: words.into(), gone: None });
        }
        let found = self.compared()?;
        let (name, words) = match (&found.branch, &found.commit) {
            (Some(branch), _) => (branch, "files.git.branch"),
            (None, Some(commit)) => (commit, "files.git.commit"),
            (None, None) => return None,
        };
        let gone = match found.gone {
            0 => None,
            1 => Some(t("files.git.gone.one").into()),
            many => Some(t_with("files.git.gone.many", number(many as usize)).into()),
        };
        Some(Branch { name: name.clone().into(), words: t_with(words, name).into(), gone })
    }

    pub(super) fn git_state(&self, position: usize) -> Option<State> {
        // Git was asked about this folder, not about those inside.
        if !self.is_at_top(position) {
            return None;
        }
        self.compared()?.states.get(&self.rows.items[position].name).copied()
    }

    /// The name, and what Git says about the item. A screen reader hears it.
    pub(super) fn with_git_words(&self, position: usize, name: &SharedString) -> SharedString {
        match self.git_state(position) {
            Some(state) => format!("{name}, {}", words(state)).into(),
            None => name.clone(),
        }
    }

    /// `None` for an item as in the last commit, and for an ignored one, which is pale instead.
    pub(super) fn git_mark(&self, position: usize, colors: &Colors) -> Option<Stateful<Div>> {
        let state = self.git_state(position)?;
        let (shape, color) = match state {
            State::Ignored => return None,
            State::Staged => ("check", colors.success),
            State::New => ("plus", colors.success),
            State::Changed => ("edit", colors.accent_text),
            State::Conflict => ("warning", colors.text),
        };
        let mark = div()
            .id(("git", position))
            .debug_selector(|| format!("git-{shape}"))
            .flex_none()
            .child(icon(shape, px(MARK)).text_color(color).into_any_element())
            .tooltip(move |window, cx| Tooltip::new(words(state)).build(window, cx));
        Some(mark)
    }

    /// What the column says. `None` for an item as in the last commit.
    pub(super) fn git_words(&self, position: usize) -> Option<&'static str> {
        self.git_state(position).map(short_words)
    }

    /// The mark with its words, for a column of its own.
    pub(super) fn git_cell(&self, position: usize, cell: Div, colors: &Colors) -> Div {
        cell.flex()
            .items_center()
            .gap(px(6.))
            .children(self.git_mark(position, colors))
            .children(self.git_words(position).map(|words| div().min_w_0().truncate().child(words)))
    }
}

/// Such as "New".
fn short_words(state: State) -> &'static str {
    t(match state {
        State::Ignored => "files.git.column.ignored",
        State::Staged => "files.git.column.staged",
        State::New => "files.git.column.new",
        State::Changed => "files.git.column.changed",
        State::Conflict => "files.git.column.conflict",
    })
}

fn words(state: State) -> &'static str {
    t(match state {
        State::Ignored => "files.git.ignored",
        State::Staged => "files.git.staged",
        State::New => "files.git.new",
        State::Changed => "files.git.changed",
        State::Conflict => "files.git.conflict",
    })
}
