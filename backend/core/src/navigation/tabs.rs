//! The tabs of one window.

use super::{Panes, Place, SavedTab};
use crate::logs::{Job, events};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TAB: AtomicU64 = AtomicU64::new(1);

/// Names one tab. It stays the same when the tab moves to another window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TabId(u64);

/// One tab with its own folders, scroll, selection and history.
#[derive(Debug)]
pub struct Tab {
    id: TabId,
    pinned: bool,
    pub panes: Panes,
}

impl Tab {
    fn new(panes: Panes) -> Self {
        Self { id: TabId(NEXT_TAB.fetch_add(1, Ordering::Relaxed)), pinned: false, panes }
    }

    /// A tab that was saved. `None` when there is nothing to show in it.
    pub fn restore(saved: SavedTab) -> Option<Self> {
        Some(Self { pinned: saved.pinned, ..Self::new(Panes::restore(saved.panes, saved.active)?) })
    }

    /// What to write down, to bring it back later.
    pub fn save(&self) -> SavedTab {
        SavedTab { pinned: self.pinned, panes: self.panes.save(), active: self.panes.active_side() as usize }
    }

    /// The name of this tab.
    pub fn id(&self) -> TabId {
        self.id
    }

    /// Whether the tab is pinned.
    pub fn is_pinned(&self) -> bool {
        self.pinned
    }
}

/// The tabs of a window in the order they are drawn, pinned ones first.
#[derive(Debug)]
pub struct Tabs {
    tabs: Vec<Tab>,
    active: usize,
}

impl Tabs {
    /// One tab that shows `place`.
    pub fn new(place: Place) -> Self {
        let mut tabs = Self { tabs: Vec::new(), active: 0 };
        tabs.open(place, true);
        tabs
    }

    /// A new window around a tab that was pulled out of another one.
    pub fn from_tab(tab: Tab) -> Self {
        Self { tabs: vec![tab], active: 0 }
    }

    /// The tabs of a saved window. `None` when none of them can be shown.
    pub fn restore(saved: Vec<SavedTab>, active: usize) -> Option<Self> {
        let mut tabs = Self { tabs: Vec::new(), active: 0 };
        let mut front = None;
        for (at, tab) in saved.into_iter().enumerate() {
            let Some(tab) = Tab::restore(tab) else { continue };
            if at == active {
                front = Some(tab.id);
            }
            tabs.insert(tab, usize::MAX);
        }
        if let Some(front) = front {
            tabs.activate(front);
        }
        (!tabs.is_empty()).then_some(tabs)
    }

    /// Opens a tab at the end. A middle-click opens it without making it active.
    pub fn open(&mut self, place: Place, activate: bool) -> TabId {
        let job = Job::start(events::TAB_OPEN);
        let tab = Tab::new(Panes::new(place));
        let id = tab.id;
        self.tabs.push(tab);
        if activate {
            self.active = self.tabs.len() - 1;
        }
        job.done(Some(self.tabs.len() as u64));
        id
    }

    /// Opens a copy with the same history next to the tab, and makes it active.
    pub fn duplicate(&mut self, id: TabId) -> Option<TabId> {
        let at = self.position(id)?;
        let job = Job::start(events::TAB_OPEN);
        let copy = Tab::new(self.tabs[at].panes.clone());
        let id = copy.id;
        self.insert(copy, at + 1);
        job.done(Some(self.tabs.len() as u64));
        Some(id)
    }

    /// Takes a tab out, to close it or to give it to another window.
    ///
    /// The one after it becomes active. When [`Self::is_empty`] is true, close the window.
    pub fn take(&mut self, id: TabId) -> Option<Tab> {
        let at = self.position(id)?;
        let tab = self.tabs.remove(at);
        if at < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.tabs.len().saturating_sub(1));
        Some(tab)
    }

    /// Puts a tab at `at`, or as near as pinned tabs allow, and makes it active.
    pub fn insert(&mut self, tab: Tab, at: usize) {
        let pinned = self.pinned_count();
        let at = if tab.pinned { at.min(pinned) } else { at.clamp(pinned, self.tabs.len()) };
        self.tabs.insert(at, tab);
        self.active = at;
    }

    /// Moves a tab to another position in this window. Pinned tabs stay in front.
    pub fn move_to(&mut self, id: TabId, to: usize) {
        self.reinsert(id, to, |_| {});
    }

    /// Pins a tab behind the other pinned ones, or lets it go to just after them.
    pub fn set_pinned(&mut self, id: TabId, pinned: bool) {
        if self.get(id).is_some_and(|tab| tab.pinned != pinned) {
            let end_of_pinned = self.pinned_count() - usize::from(!pinned);
            self.reinsert(id, end_of_pinned, |tab| tab.pinned = pinned);
        }
    }

    /// Makes a tab active.
    pub fn activate(&mut self, id: TabId) {
        self.active = self.position(id).unwrap_or(self.active);
    }

    /// Makes the next tab active. After the last comes the first.
    pub fn activate_next(&mut self) {
        self.active = (self.active + 1) % self.tabs.len().max(1);
    }

    /// Makes the tab before active. Before the first comes the last.
    pub fn activate_previous(&mut self) {
        self.active = self.active.checked_sub(1).unwrap_or(self.tabs.len().saturating_sub(1));
    }

    /// The active tab. `None` only when the last tab was taken out.
    pub fn active(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    /// The active tab, to change it.
    pub fn active_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    /// Finds a tab, for results that arrive later. `None` when it was closed or moved away.
    pub fn get(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    /// Finds a tab to change it.
    pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|tab| tab.id == id)
    }

    /// All tabs in the order they are drawn.
    pub fn all(&self) -> &[Tab] {
        &self.tabs
    }

    /// Whether the last tab is gone and the window should close.
    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    /// Takes a tab out, changes it and puts it back, without changing which tab is active.
    fn reinsert(&mut self, id: TabId, at: usize, change: impl FnOnce(&mut Tab)) {
        let active = self.active().map(Tab::id);
        if let Some(mut tab) = self.take(id) {
            change(&mut tab);
            self.insert(tab, at);
        }
        if let Some(active) = active {
            self.activate(active);
        }
    }

    fn position(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    fn pinned_count(&self) -> usize {
        self.tabs.iter().filter(|tab| tab.pinned).count()
    }
}

#[cfg(test)]
#[path = "../../tests/unit/navigation/tabs.rs"]
mod tests;
