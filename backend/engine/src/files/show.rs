//! Sorts, groups and filters the rows of an open folder, and sends them.

use std::time::SystemTime;

use backend_core::{
    items::{Filter, Filtered, Today, fold, group_items, groups, sort_items},
    logs::{Job, events},
    navigation::Place,
};

use super::{FolderEvent, Look, Message, Rows, clock_offset, folder::Folder};

impl Folder<'_> {
    fn today(&self) -> Today {
        let today = Today::new(SystemTime::now(), clock_offset());
        if self.place == Place::Photos { today.in_months() } else { today }
    }

    /// Takes the newest look and keeps everything else for later. True when there was one.
    pub(super) fn take_looks(&mut self) -> bool {
        let mut is_new = false;
        while let Ok(message) = self.messages.try_recv() {
            match message {
                Message::Look(look) => {
                    self.set_look(look);
                    is_new = true;
                }
                other => self.waiting.push_back(other),
            }
        }
        is_new
    }

    pub(super) fn set_look(&mut self, look: Look) {
        match Filter::new(&look.filter) {
            Ok(filter) => (self.filter, self.rows.is_filter_bad) = (filter, false),
            Err(_) => self.rows.is_filter_bad = true,
        }
        let is_order_new = (look.order, look.group) != (self.look.order, self.look.group);
        self.look = look;
        // While the folder itself is being read, those inside wait.
        if self.is_listed && self.show_below(&self.look.open.clone(), self.look.is_flat) {
            self.sort();
        } else if is_order_new && !self.rows.items.is_empty() {
            let job = Job::start(events::VIEW_ARRANGE);
            self.sort();
            job.done(Some(self.sorted.len() as u64));
        }
    }

    pub(super) fn sort(&mut self) {
        let (cancel, today) = (self.cancel, self.today());
        if let Some(sorted) = sort_items(&self.rows.items, self.look.order, &|| cancel.is_stopped()) {
            self.sorted = sorted;
            self.ranks = match self.look.group {
                Some(by) => group_items(&self.rows.items, &mut self.sorted, by, self.look.order, today),
                None => Vec::new(),
            };
            self.put_below();
        }
    }

    pub(super) fn send(&mut self, places: Option<Vec<Option<usize>>>) {
        let cancel = self.cancel;
        // Stopped means nobody waits for the rows any more.
        if cancel.is_stopped() {
            return;
        }
        let filtered = self.filter.apply(&self.rows.items, &self.sorted, self.look.show, &|| cancel.is_stopped());
        let Some(filtered) = filtered else { return };
        let Filtered { mut visible, filtered_out } = filtered;
        self.hide_below_hidden(&mut visible);
        let places = places.or_else(|| self.moved.take());
        let mut groups = match self.look.group {
            Some(by) => groups(&self.rows.items, &visible, by, &self.ranks, self.today()),
            None => Vec::new(),
        };
        fold(&mut groups, &mut visible, &self.look.folded);
        let rows = Rows { visible, groups, filtered_out, places, ..self.rows.clone() };
        self.events.send(FolderEvent::Rows(rows));
    }
}
