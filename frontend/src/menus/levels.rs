//! The two levels of a right-click menu: what most people use daily, and beside it "More" and "Other apps".

use std::collections::HashSet;

use backend_core::settings::MenuEdit;
use backend_engine::menus::Target;
use gpui::{Context, Pixels, Point, Window};

use super::{
    edit::{comes_later, edited},
    editor::{Editing, change, reset},
    layer::MenuLayer,
    others::{CLOUD, is_on},
    rows::{Menu, Row},
    scripts::SCRIPTS,
    width,
};
use crate::app::Run;

pub const MORE: &str = "menus.more";
pub const OTHERS: &str = "menus.others";
/// The list in "More" for the group with [`CHECKS`], when that is longer than [`MOST_TOOLS`].
pub const TOOLS: &str = "menus.tools";
const CHECKS: &str = "menus.check_for_viruses";
const MOST_TOOLS: usize = 2;
/// The only row of "Other apps" as long as more may come, or when nothing came.
pub const WAITING: &str = "menus.others.looking";
pub const NOTHING: &str = "menus.others.none";

/// The rows by where they are.
#[derive(Clone, Default)]
pub struct Levels {
    pub first: Menu,
    /// The groups of "More".
    pub more: Vec<Vec<Row>>,
    /// What other programs added. `None` where they are not asked.
    pub others: Option<Vec<Row>>,
}

/// A menu before the user's changes, with all that has come until now.
#[derive(Default)]
pub struct Plain {
    /// Changes are kept for each of these, such as ".txt". Empty for a menu that cannot be changed.
    pub kind: String,
    pub levels: Levels,
    /// What other programs are asked about.
    pub target: Option<Target>,
    /// Some of them have not answered.
    pub is_waiting: bool,
    /// The scripts came when "More" was open already, so they are below everything there.
    pub is_late: bool,
}

/// What the open menu needs to be made again when something comes.
pub struct Live {
    pub edit: MenuEdit,
    /// Entries that come later and have a grey row at their place until then.
    pub awaited: HashSet<String>,
    /// `None` when the user cannot change it.
    pub editing: Option<Editing>,
}

impl Levels {
    pub fn all_mut(&mut self) -> impl Iterator<Item = &mut Row> {
        self.first.all_mut().chain(self.more.iter_mut().flatten()).chain(self.others.iter_mut().flatten())
    }

    pub fn all(&self) -> impl Iterator<Item = &Row> {
        self.first.all().chain(self.more.iter().flatten()).chain(self.others.iter().flatten())
    }

    pub fn is_empty(&self) -> bool {
        self.first.is_empty() && self.more.iter().all(Vec::is_empty)
    }
}

impl Plain {
    /// The menu as it is on the screen.
    pub fn shown(&self, live: &Live) -> Menu {
        let is_awaited = |id: &str| live.awaited.contains(id);
        let Levels { mut first, mut more, others } = edited(&self.levels, &live.edit, false, &is_awaited);
        more.retain(|group| !group.is_empty());
        // What the cloud service adds comes late, so it is below everything that would move.
        more.sort_by_key(|group| group[0].id() == CLOUD);
        let mut last = Vec::new();
        if first.is_empty() && more.is_empty() {
            // Everything is hidden. One click brings it back.
            last.extend(live.editing.clone().map(reset));
        }
        let change = live.editing.clone().map(change);
        if more.is_empty() {
            last.extend(change);
        } else {
            let late =
                more.iter().position(|group| group[0].id() == CLOUD || (self.is_late && group[0].id() == SCRIPTS));
            let end = late.unwrap_or(more.len());
            more.insert(end, change.into_iter().collect());
            more.iter_mut().for_each(fold_tools);
            last.push(Row::sub("more", MORE, Menu::new(more)));
        }
        if let Some(rows) = others {
            let note = match (self.is_waiting, rows.is_empty()) {
                (true, _) => Some(Row::note(WAITING)),
                (false, is_empty) => is_empty.then(|| Row::note(NOTHING)),
            };
            last.push(Row::sub("shapes", OTHERS, Menu::new(vec![rows, note.into_iter().collect()])));
        }
        first.groups.push(last);
        Menu { tiles: first.tiles, ..Menu::new(first.groups) }
    }
}

/// Makes one row of all that looks into the files or changes them.
fn fold_tools(group: &mut Vec<Row>) {
    if group.len() > MOST_TOOLS && group.iter().any(|row| row.id() == CHECKS) {
        *group = vec![Row::sub("ruler", TOOLS, Menu::new(vec![std::mem::take(group)]))];
    }
}

impl MenuLayer {
    /// Opens a menu that comes in levels when none is open, and asks for what is added to it later.
    #[expect(clippy::too_many_arguments, reason = "each is one thing that a menu needs")]
    pub(super) fn start(
        &mut self,
        kind: String,
        mut levels: Levels,
        target: Option<Target>,
        position: Point<Pixels>,
        run: Run,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let has_others = target.is_some() && is_on(cx);
        if !has_others {
            // Without a row for them, they stay within reach.
            levels.more.extend(levels.others.take().filter(|rows| !rows.is_empty()));
        } else {
            levels.others.get_or_insert_default();
        }
        self.plain = Plain { kind, levels, target, is_waiting: has_others, is_late: false };
        self.open_plain(position, run.clone(), window, cx);
        self.ask_scripts(run, cx);
        self.ask_others(cx);
    }

    /// Opens what is in `plain`, with the changes of the user.
    pub(super) fn open_plain(&mut self, corner: Point<Pixels>, run: Run, window: &mut Window, cx: &mut Context<Self>) {
        let edit = self.changes(cx);
        let may_come = |id: &&String| {
            let is_asked =
                if *id == SCRIPTS { self.plain.target.is_some() } else { self.plain.levels.others.is_some() };
            comes_later(id) && is_asked && !self.missed.contains(*id)
        };
        let awaited = edit.first.iter().chain(&edit.pinned).filter(may_come).cloned().collect();
        let editing = (!self.plain.kind.is_empty()).then(|| Editing { corner, run: run.clone() });
        let live = Live { edit, awaited, editing };
        self.place(self.plain.shown(&live), corner, run, window, cx);
        if let Some(open) = &mut self.open {
            open.live = Some(live);
        }
    }

    /// Makes the open menu again after something came. Rows only come at the end, so what is lit stays.
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.open
            && let Some(live) = &open.live
        {
            let mut menu = self.plain.shown(live);
            width::keep(&mut menu, &open.menu);
            menu.unfold(&open.unfolded);
            open.menu = menu;
            cx.notify();
        }
    }
}
