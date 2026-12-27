//! The tabs of one window.

use super::{Panes, Place};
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
mod tests {
    use super::*;
    use crate::items::SavedSelection;

    fn folder(name: usize) -> Place {
        Place::Folder(format!(r"C:\{name}").into())
    }

    /// Tabs 0, 1, 2 and 3. The first is active.
    fn four() -> (Tabs, [TabId; 4]) {
        let mut tabs = Tabs::new(folder(0));
        let first = tabs.all()[0].id();
        let ids = [first, tabs.open(folder(1), false), tabs.open(folder(2), false), tabs.open(folder(3), false)];
        (tabs, ids)
    }

    fn order(tabs: &Tabs, ids: &[TabId]) -> Vec<usize> {
        tabs.all().iter().map(|tab| ids.iter().position(|id| *id == tab.id()).unwrap()).collect()
    }

    fn active(tabs: &Tabs) -> TabId {
        tabs.active().unwrap().id()
    }

    #[test]
    fn closing_goes_to_the_next_tab_and_the_last_one_empties_the_window() {
        let (mut tabs, ids) = four();
        assert_eq!(active(&tabs), ids[0]);
        tabs.activate(ids[2]);
        assert!(tabs.take(ids[0]).is_some());
        assert_eq!(active(&tabs), ids[2]);
        tabs.take(ids[2]);
        assert_eq!(active(&tabs), ids[3]);
        tabs.take(ids[3]);
        assert_eq!(active(&tabs), ids[1]);
        assert!(tabs.take(ids[3]).is_none() && !tabs.is_empty());
        tabs.take(ids[1]);
        assert!(tabs.is_empty() && tabs.active().is_none());
        // Keys that still arrive while the window closes do no harm.
        tabs.activate_next();
        tabs.activate_previous();
        assert_eq!(tabs.open(folder(9), true), active(&tabs));
    }

    #[test]
    fn reordering_and_pinning_keep_the_active_tab() {
        let (mut tabs, ids) = four();
        tabs.move_to(ids[0], 2);
        assert_eq!(order(&tabs, &ids), [1, 2, 0, 3]);
        tabs.move_to(ids[3], 0);
        assert_eq!(order(&tabs, &ids), [3, 1, 2, 0]);
        tabs.set_pinned(ids[2], true);
        tabs.set_pinned(ids[0], true);
        tabs.set_pinned(ids[0], true);
        assert_eq!(order(&tabs, &ids), [2, 0, 3, 1]);
        // Nothing gets in front of pinned tabs, and pinned tabs stay together.
        tabs.move_to(ids[1], 0);
        tabs.move_to(ids[2], 99);
        assert_eq!(order(&tabs, &ids), [0, 2, 1, 3]);
        tabs.set_pinned(ids[0], false);
        assert_eq!(order(&tabs, &ids), [2, 0, 1, 3]);
        assert_eq!(active(&tabs), ids[0]);
        tabs.activate_previous();
        tabs.activate_previous();
        assert_eq!(active(&tabs), ids[3]);
        tabs.activate_next();
        assert_eq!(active(&tabs), ids[2]);
    }

    #[test]
    fn a_duplicate_has_its_own_history() {
        let (mut tabs, ids) = four();
        tabs.active_mut().unwrap().panes.active_mut().go(folder(7));
        tabs.set_pinned(ids[0], true);
        let copy = tabs.duplicate(ids[0]).unwrap();
        assert_eq!((active(&tabs), tabs.all()[1].id()), (copy, copy));
        assert!(!tabs.get(copy).unwrap().is_pinned());
        assert!(tabs.get_mut(copy).unwrap().panes.active_mut().back());
        assert_eq!(tabs.get(ids[0]).unwrap().panes.active().current().place, folder(7));
    }

    #[test]
    fn a_tab_moves_to_another_window_with_everything_it_has() {
        let (mut tabs, ids) = four();
        let saved = SavedSelection { names: vec!["x".into()], focused: None };
        let history = tabs.get_mut(ids[1]).unwrap().panes.active_mut();
        history.leave(33.0, saved.clone());
        history.go(folder(8));

        let mut window = Tabs::from_tab(tabs.take(ids[1]).unwrap());
        assert!(tabs.get(ids[1]).is_none());
        tabs.insert(window.take(ids[1]).unwrap(), 2);
        assert!(window.is_empty());
        assert_eq!(order(&tabs, &ids), [0, 2, 1, 3]);
        assert_eq!(active(&tabs), ids[1]);
        let history = tabs.active_mut().unwrap().panes.active_mut();
        assert!(history.back());
        assert_eq!((history.current().scroll, &history.current().selection), (33.0, &saved));
    }
}
