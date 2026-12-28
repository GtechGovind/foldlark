//! Which view a folder opens with, and remembering how it was left.

use std::{
    io,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use backend_core::{
    items::{Item, Kind},
    logs::{Job, events},
    navigation::Place,
    settings::{View, ViewSource, main_kind, rule_for},
};

use crate::{Running, Shared, settings::SettingsStore};

type Waiting = Arc<Mutex<Vec<(Place, Option<View>)>>>;

/// The view of every folder. Cheap to clone.
#[derive(Clone)]
pub struct Views {
    shared: Shared,
    settings: SettingsStore,
    /// Changes that are not in the database yet. `None` forgets the view.
    waiting: Waiting,
}

/// What a folder opens with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub view: View,
    pub source: ViewSource,
    /// What most files in it are.
    pub content: Option<Kind>,
}

impl Views {
    pub(crate) fn new(shared: &Shared, settings: &SettingsStore) -> Self {
        Self { shared: shared.clone(), settings: settings.clone(), waiting: Arc::default() }
    }

    /// The view for `place`, with its first items. It may wait for the database, so never call it from the window.
    pub fn find(&self, place: &Place, items: &[Item]) -> Found {
        let job = Job::start(events::VIEW_RULE);
        let (is_on, usual, rules) = self
            .settings
            .read(|settings| (settings.remember_views, settings.usual_view(), settings.view_rules.clone()));
        let own = if is_on { self.own(place) } else { Ok(None) };
        let (folder, content) = match place {
            Place::Folder(folder) => (Some(folder), main_kind(items)),
            _ => (None, None),
        };
        let rule = || rule_for(folder?, content, &rules);
        let (view, source) = match &own {
            Ok(Some(view)) => (view.clone(), ViewSource::Own),
            // Without the database the folder still opens, only not as it was left.
            _ => match rule() {
                Some(rule) => (rule.view.clone(), ViewSource::Rule(rule.applies.clone())),
                None => (usual, ViewSource::Usual),
            },
        };
        match own {
            Ok(_) => job.done(None),
            Err(code) => job.failed(code),
        }
        Found { view, source, content }
    }

    fn own(&self, place: &Place) -> Result<Option<View>, &'static str> {
        if let Some((_, view)) = self.lock().iter().rev().find(|(other, _)| other == place) {
            return Ok(view.clone());
        }
        let read = self.shared.with_store(|store| store.view(place));
        read.and_then(|view| view).map_err(|error| error.code())
    }

    /// Remembers how `place` looks now. `None` forgets it. Sends a short reason when it could not be saved.
    ///
    /// Dropping the job does not stop it. The newest change always wins, also over one that is still on its way.
    pub fn remember(&self, place: &Place, view: Option<View>) -> io::Result<Running<&'static str>> {
        self.lock().push((place.clone(), view));
        let views = self.clone();
        Running::start("save view", move |events, _| {
            let saved = views.shared.with_store(|store| {
                // Read only now, inside the database's own lock, so that an older change never comes last.
                let waiting = views.lock().clone();
                let result = waiting.iter().try_for_each(|(place, view)| match view {
                    Some(view) => store.save_view(place, view),
                    None => store.forget_view(place),
                });
                views.lock().drain(..waiting.len());
                result
            });
            if let Err(error) = saved.and_then(|result| result) {
                events.send(error.code());
            }
        })
    }

    /// A panic in another worker leaves whole entries behind, so carry on.
    fn lock(&self) -> MutexGuard<'_, Vec<(Place, Option<View>)>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
#[path = "../tests/unit/views.rs"]
mod tests;
