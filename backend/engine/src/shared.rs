//! What several areas need: the app's data folder and its one database.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use backend_core::store::{Store, StoreError};

use crate::organise::Memory;

#[derive(Clone)]
pub struct Shared {
    pub data: Arc<Path>,
    /// Tags, notes and collections, which file work moves along.
    pub organised: Arc<Mutex<Memory>>,
    store: Arc<Mutex<Opened>>,
}

#[derive(Default)]
struct Opened {
    store: Option<Store>,
    damaged_copy: Option<PathBuf>,
}

impl Shared {
    pub fn new(data: &Path) -> Self {
        Self { data: data.into(), organised: Arc::default(), store: Arc::default() }
    }

    /// Runs `work` with the database, opening it the first time. Only from a worker thread.
    pub fn with_store<T>(&self, work: impl FnOnce(&mut Store) -> T) -> Result<T, StoreError> {
        let mut opened = self.lock();
        if opened.store.is_none() {
            let (store, damaged_copy) = Store::open(&self.data.join("app.db"))?;
            *opened = Opened { store: Some(store), damaged_copy };
        }
        opened.store.as_mut().map(work).ok_or(StoreError::Failed)
    }

    /// Where a damaged database was kept, once, so the user can be told.
    pub fn take_damaged_copy(&self) -> Option<PathBuf> {
        self.lock().damaged_copy.take()
    }

    /// A panic in another worker does not make the database itself wrong, so carry on.
    fn lock(&self) -> MutexGuard<'_, Opened> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
