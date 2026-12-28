//! What several areas need: the app's data folder and its one database.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use backend_core::store::{Store, StoreError};

#[derive(Clone)]
pub struct Shared {
    pub data: Arc<Path>,
    /// Where icons are kept that folders of the user point to, so they must stay.
    pub icons: Arc<Path>,
    store: Arc<Mutex<Opened>>,
}

#[derive(Default)]
struct Opened {
    store: Option<Store>,
    damaged_copy: Option<PathBuf>,
}

impl Shared {
    pub fn new(data: &Path) -> Self {
        Self { data: data.into(), icons: data.join("folder-icons").into(), store: Arc::default() }
    }

    /// Nothing gets into the user's own `data`, except pictures for folders that the user gives a colour.
    pub fn in_memory(own: &Path, data: &Path) -> Result<Self, StoreError> {
        let opened = Opened { store: Some(Store::in_memory()?), damaged_copy: None };
        let store = Arc::new(Mutex::new(opened));
        Ok(Self { data: own.into(), icons: data.join("folder-icons").into(), store })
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

    /// Closes the database, after any work that still uses it. It opens again when it is needed.
    pub fn close(&self) {
        self.lock().store = None;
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

/// Writes a file of the app so that a power cut leaves either the old or the new one.
pub fn replace_file(folder: &Path, name: &str, text: &[u8]) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let new = folder.join(format!("{name}.new"));
    let mut made = File::create(&new)?;
    made.write_all(text)?;
    // Without this, a power cut could leave the new name with empty content.
    made.sync_all()?;
    drop(made);
    fs::rename(&new, folder.join(name))
}
