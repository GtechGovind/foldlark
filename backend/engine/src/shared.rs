//! What several areas need: the app's data folder and its one database.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use backend_core::store::{Store, StoreError};

use crate::{organise::Memory, present::Present};

#[derive(Clone)]
pub struct Shared {
    pub data: Arc<Path>,
    /// Tags, notes and collections, which file work moves along.
    pub organised: Arc<Mutex<Memory>>,
    /// Where icons are kept that folders of the user point to, so they must stay.
    pub icons: Arc<Path>,
    present: Arc<Present>,
    store: Arc<Mutex<Opened>>,
    /// The database with tags, notes and collections, and its folder. A private window has the one of the user here,
    /// because these are kept on purpose. Everything else it would remember ends with it.
    marks: (Arc<Mutex<Opened>>, Arc<Path>),
}

#[derive(Default)]
struct Opened {
    store: Option<Store>,
    damaged_copy: Option<PathBuf>,
}

impl Shared {
    pub fn new(data: &Path) -> Self {
        let (data, store): (Arc<Path>, _) = (data.into(), Arc::<Mutex<Opened>>::default());
        Self {
            data: data.clone(),
            organised: Arc::default(),
            icons: data.join("folder-icons").into(),
            present: Arc::default(),
            store: store.clone(),
            marks: (store, data),
        }
    }

    /// Nothing gets into the user's own `data`, except what the user adds to files: tags, notes, collections, and
    /// pictures for folders that get a colour.
    pub fn in_memory(own: &Path, data: &Path) -> Result<Self, StoreError> {
        let opened = Opened { store: Some(Store::in_memory()?), damaged_copy: None };
        let store = Arc::new(Mutex::new(opened));
        Ok(Self {
            data: own.into(),
            organised: Arc::default(),
            icons: data.join("folder-icons").into(),
            present: Arc::default(),
            store,
            marks: (Arc::default(), data.into()),
        })
    }

    /// Does `work`, unless another copy of the app uses the same data. Then what looks left over may be in use.
    pub fn when_alone<T>(&self, work: impl FnOnce() -> T) -> Option<T> {
        self.present.when_alone(&self.data, work)
    }

    /// Runs `work` with the database, opening it the first time. Only from a worker thread.
    pub fn with_store<T>(&self, work: impl FnOnce(&mut Store) -> T) -> Result<T, StoreError> {
        with(&self.store, &self.data, work)
    }

    /// The same for the database with tags, notes and collections.
    pub fn with_marks<T>(&self, work: impl FnOnce(&mut Store) -> T) -> Result<T, StoreError> {
        with(&self.marks.0, &self.marks.1, work)
    }

    /// Whether file work saves where marked items went. A private window forgets its work, so they must be looked for.
    pub fn follows_marks(&self) -> bool {
        Arc::ptr_eq(&self.store, &self.marks.0)
    }

    /// What the passwords of a private window begin with. `None` for the usual copy.
    pub fn private_name(&self) -> Option<String> {
        let name = self.data.file_name().filter(|_| !self.follows_marks());
        name.map(|name| name.to_string_lossy().into_owned())
    }

    /// Closes the database, after any work that still uses it. It opens again when it is needed.
    pub fn close(&self) {
        self.present.leave();
        lock(&self.store).store = None;
        lock(&self.marks.0).store = None;
    }

    /// Where a damaged database was kept, once, so the user can be told.
    pub fn take_damaged_copy(&self) -> Option<PathBuf> {
        lock(&self.store).damaged_copy.take()
    }
}

fn with<T>(place: &Mutex<Opened>, data: &Path, work: impl FnOnce(&mut Store) -> T) -> Result<T, StoreError> {
    let mut opened = lock(place);
    if opened.store.is_none() {
        let (store, damaged_copy) = Store::open(&data.join("app.db"))?;
        *opened = Opened { store: Some(store), damaged_copy };
    }
    opened.store.as_mut().map(work).ok_or(StoreError::Failed)
}

/// A panic in another worker does not make the database itself wrong, so carry on.
fn lock(place: &Mutex<Opened>) -> MutexGuard<'_, Opened> {
    place.lock().unwrap_or_else(PoisonError::into_inner)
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
