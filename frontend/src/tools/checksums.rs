//! Makes checksums of the selected files, or checks files with a list of them.

use backend_core::items::ItemPath;
use backend_engine::checksums::{HashKind, Sum, SumEvent, SumFile, is_hash, list_folder, list_kind, write_list};
use gpui::{
    App, AppContext, ClipboardItem, Context, Entity, FocusHandle, ScrollStrategy, Subscription, Task,
    UniformListScrollHandle, Window,
};
use gpui_component::input::{InputEvent, InputState};

use super::cover::on_escape;
use crate::{
    app::{Backend, Command, FileWork, Run},
    transfers,
    ui::text::{number, size, t, t_with},
};

pub struct Checksums {
    pub(super) run: Run,
    pub(super) focus: FocusHandle,
    pub(super) work: Work,
    pub(super) kind: HashKind,
    pub(super) files: Vec<SumFile>,
    /// As many as are ready, in the order of the files.
    pub(super) sums: Vec<Sum>,
    pub(super) state: State,
    bytes: u64,
    read: u64,
    /// Lines of the list that say nothing we know.
    other_lines: usize,
    /// A checksum from elsewhere, such as from the page of a download.
    pub(super) compare: Entity<InputState>,
    pub(super) scroll: UniformListScrollHandle,
    pub(super) row: usize,
    /// Dropping it stops the reading.
    reading: Task<()>,
    _events: [Subscription; 2],
}

pub(super) enum Work {
    Make(Vec<ItemPath>),
    /// Check the files that this list names.
    Check(ItemPath),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    /// The files are not known yet.
    Looking,
    Reading,
    Ready,
    Failed(&'static str),
}

/// How a file compares with what is known about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Match {
    Unknown,
    Right,
    Wrong,
}

impl Checksums {
    /// Checks when the only item is a list of checksums, and otherwise makes them.
    pub fn new(items: Vec<ItemPath>, run: Run, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let work = match <[ItemPath; 1]>::try_from(items) {
            Ok([list]) if list_kind(&list).is_some() => Work::Check(list),
            Ok(one) => Work::Make(one.into()),
            Err(items) => Work::Make(items),
        };
        let focus = cx.focus_handle();
        let compare = cx.new(|cx| InputState::new(window, cx).placeholder(t("tools.sums.compare")));
        let events = [
            on_escape(&focus, cx, |page, window, cx| (page.run)(Command::CloseCover, window, cx)),
            cx.subscribe(&compare, |page, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    page.follow_wanted(cx);
                }
            }),
        ];
        let mut page = Self {
            run,
            focus,
            work,
            kind: HashKind::default(),
            files: Vec::new(),
            sums: Vec::new(),
            state: State::Looking,
            bytes: 0,
            read: 0,
            other_lines: 0,
            compare,
            scroll: UniformListScrollHandle::new(),
            row: 0,
            reading: Task::ready(()),
            _events: events,
        };
        page.start(cx);
        page
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.focus(window, cx);
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        let files = Backend::engine(cx).files;
        let running = match &self.work {
            Work::Make(items) => files.make_checksums(items.clone(), self.kind),
            Work::Check(list) => files.check_checksums(list.clone()),
        };
        self.sums.clear();
        self.read = 0;
        self.state = State::Looking;
        cx.notify();
        let Ok(running) = running else {
            self.state = State::Failed("failed");
            return;
        };
        self.reading = cx.spawn(async move |page, cx| {
            while let Some(event) = running.next().await {
                if page.update(cx, |page, cx| page.heard(event, cx)).is_err() {
                    return;
                }
            }
            let _ = page.update(cx, |page, cx| {
                if page.state == State::Reading {
                    page.state = State::Ready;
                    cx.notify();
                }
            });
        });
    }

    fn heard(&mut self, event: SumEvent, cx: &mut Context<Self>) {
        match event {
            SumEvent::Files { files, bytes, other_lines } => {
                (self.files, self.bytes, self.other_lines) = (files, bytes, other_lines);
                self.state = State::Reading;
            }
            SumEvent::Progress(read) => self.read = read,
            SumEvent::Sum(_, sum) => self.sums.push(sum),
            SumEvent::Failed(code) => self.state = State::Failed(code),
        }
        cx.notify();
    }

    pub(super) fn set_kind(&mut self, kind: HashKind, cx: &mut Context<Self>) {
        if self.kind != kind {
            self.kind = kind;
            self.start(cx);
        }
    }

    /// The checksum in the box, if it is one.
    pub(super) fn wanted(&self, cx: &App) -> Option<String> {
        let text = self.compare.read(cx).value();
        // People also copy a whole line with the name of the file.
        text.split_whitespace()
            .map(|word| word.trim_start_matches('*'))
            .find(|word| is_hash(word))
            .map(str::to_lowercase)
    }

    /// A pasted MD5 needs MD5 sums, and the longer ones need one of the others.
    pub(super) fn follow_wanted(&mut self, cx: &mut Context<Self>) {
        if let Some(wanted) = self.wanted(cx)
            && wanted.len() != self.kind.length()
        {
            let fits = |kind: &&HashKind| kind.length() == wanted.len();
            if let Some(kind) = HashKind::ALL.iter().find(fits) {
                self.set_kind(*kind, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn compared(&self, sum: &Sum, wanted: Option<&str>) -> Match {
        match sum {
            Sum::Right(_) => Match::Right,
            Sum::Wrong(_) => Match::Wrong,
            Sum::Made(hash) if wanted == Some(hash.as_str()) => Match::Right,
            // With many files, the others are not wrong: the checksum belongs to one of them.
            Sum::Made(_) if wanted.is_some() && self.files.len() == 1 => Match::Wrong,
            Sum::Made(_) | Sum::None(_) => Match::Unknown,
        }
    }

    /// How far it is or what came out, in a few words.
    pub(super) fn status(&self, wanted: Option<&str>) -> String {
        let files = || match self.files.len() {
            1 => t("tools.sums.one").to_owned(),
            many => t_with("tools.sums.many", number(many)),
        };
        let mut words = match self.state {
            State::Looking => return t("tools.sums.looking").into(),
            State::Failed(code) => return why(code).into(),
            State::Reading => {
                let read = t_with("tools.sums.reading", size(self.read)).replacen("{}", &size(self.bytes), 1);
                return format!("{}, {read}", files());
            }
            State::Ready => vec![files()],
        };
        let count = |what: Match| self.sums.iter().filter(|sum| self.compared(sum, wanted) == what).count();
        match self.work {
            Work::Check(_) => match self.sums.len() - count(Match::Right) {
                0 => words.push(t("tools.sums.all_right").into()),
                1 => words.push(t("tools.sums.one_wrong").into()),
                bad => words.push(t_with("tools.sums.not_right", number(bad))),
            },
            Work::Make(_) if wanted.is_some() && count(Match::Right) == 0 => {
                words.push(t("tools.sums.no_match").into())
            }
            Work::Make(_) if wanted.is_some() => words.push(t("tools.sums.right").into()),
            Work::Make(_) => {}
        }
        if self.other_lines > 0 {
            words.push(t_with("tools.sums.other_lines", number(self.other_lines)));
        }
        words.join(", ")
    }

    /// A list with every checksum that was made.
    fn text(&self) -> String {
        let line = |(file, sum): (&'_ SumFile, &'_ Sum)| match sum {
            Sum::Made(hash) => Some((hash.clone(), file.name.clone())),
            _ => None,
        };
        let lines: Vec<_> = self.files.iter().zip(&self.sums).filter_map(line).collect();
        write_list(lines.iter().map(|(hash, name)| (hash.as_str(), name.as_path())))
    }

    pub(super) fn has_list(&self) -> bool {
        self.state == State::Ready && self.sums.iter().any(|sum| matches!(sum, Sum::Made(_)))
    }

    pub(super) fn copy_all(&self, cx: &mut App) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.text().trim_end().to_owned()));
    }

    pub(super) fn copy_row(&self, row: usize, cx: &mut App) {
        if let Some(Sum::Made(hash) | Sum::Right(hash) | Sum::Wrong(hash)) = self.sums.get(row) {
            cx.write_to_clipboard(ClipboardItem::new_string(hash.clone()));
        }
    }

    /// The list names its files from where it lies, so it needs a folder that all of them are in.
    pub(super) fn can_save(&self) -> bool {
        self.has_list() && matches!(&self.work, Work::Make(items) if list_folder(items).is_some())
    }

    /// Puts the list beside the files, under the name of the file when there is only one.
    pub(super) fn save(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Work::Make(items) = &self.work else { return };
        let Some(inside) = list_folder(items).map(ToOwned::to_owned) else { return };
        let name = match items.as_slice() {
            [one] => one.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            _ => t("tools.sums.list_name").into(),
        };
        let name = format!("{name}.{}", self.kind.ending());
        let work = FileWork::Save { inside, name, content: self.text().into_bytes() };
        (self.run)(Command::Work(work), window, cx);
    }

    pub(super) fn go_to_row(&mut self, row: usize, cx: &mut Context<Self>) {
        self.row = row.min(self.files.len().saturating_sub(1));
        self.scroll.scroll_to_item(self.row, ScrollStrategy::Nearest);
        cx.notify();
    }
}

/// Why a file has no checksum.
pub(super) fn why(code: &'static str) -> &'static str {
    match code {
        "file_changed" => t("tools.sums.error.file_changed"),
        "being_written" => t("tools.sums.error.being_written"),
        "cloud_only" => t("tools.sums.error.cloud_only"),
        "no_checksums" => t("tools.sums.error.no_checksums"),
        "too_large" => t("tools.sums.error.too_large"),
        other => transfers::error(other),
    }
}
