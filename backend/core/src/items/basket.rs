//! Items collected from many folders, to do one thing with all of them.

use std::collections::HashSet;

use super::ItemPath;
use crate::logs::{Job, events};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// Nobody has looked yet.
    Unknown,
    File,
    Folder,
    /// Moved or deleted since it was collected.
    Gone,
}

/// In the order they were collected, each once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Basket(Vec<(ItemPath, Held)>);

impl Basket {
    /// Says how many were not here yet.
    pub fn add(&mut self, items: impl IntoIterator<Item = ItemPath>) -> usize {
        self.change(|all| {
            let known: HashSet<ItemPath> = all.iter().map(|(path, _)| path.clone()).collect();
            let mut new = HashSet::new();
            for item in items {
                if !known.contains(&item) && new.insert(item.clone()) {
                    all.push((item, Held::Unknown));
                }
            }
        })
    }

    /// Says how many were here.
    pub fn remove(&mut self, items: &[ItemPath]) -> usize {
        let items: HashSet<&ItemPath> = items.iter().collect();
        self.change(|all| all.retain(|(path, _)| !items.contains(path)))
    }

    pub fn clear(&mut self) {
        self.change(Vec::clear);
    }

    /// Keeps what a look at the disk found. An item that was taken out meanwhile stays out.
    pub fn found(&mut self, item: &ItemPath, held: Held) {
        if let Some((_, known)) = self.0.iter_mut().find(|(path, _)| path == item) {
            *known = held;
        }
    }

    pub fn all(&self) -> &[(ItemPath, Held)] {
        &self.0
    }

    pub fn paths(&self) -> Vec<ItemPath> {
        self.0.iter().map(|(path, _)| path.clone()).collect()
    }

    pub fn gone(&self) -> usize {
        self.0.iter().filter(|(_, held)| *held == Held::Gone).count()
    }

    fn change(&mut self, change: impl FnOnce(&mut Vec<(ItemPath, Held)>)) -> usize {
        let job = Job::start(events::BASKET_CHANGE);
        let before = self.0.len();
        change(&mut self.0);
        job.done(Some(self.0.len() as u64));
        before.abs_diff(self.0.len())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/items/basket.rs"]
mod tests;
