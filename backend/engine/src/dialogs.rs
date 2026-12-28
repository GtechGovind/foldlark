//! Recent folders in the Open and Save windows of other programs, through the plugin `dialog-helper`.

use std::{io, sync::Arc, thread, time::Duration};

use plugin_api::{
    Plugin, PluginError,
    dialogs::{DialogNews, DialogQuestion, MOST_FOLDERS},
};

pub use plugin_api::dialogs::DialogWords;

use crate::{Cancel, Running, Shared, home::Home};

/// It says that it is alive three times as often.
const SILENCE: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct Dialogs {
    shared: Shared,
    home: Home,
}

impl Dialogs {
    pub(crate) fn new(shared: &Shared, home: &Home) -> Self {
        Self { shared: shared.clone(), home: home.clone() }
    }

    /// Stands beside those windows until the job is dropped. An event comes only when that is over because of a
    /// problem, with a short reason.
    pub fn follow(&self, words: DialogWords) -> io::Result<Running<&'static str>> {
        // A new one each time, so that turning it off and on helps after trouble.
        let watch = Watch { plugin: Plugin::new("dialog-helper", &self.shared.data).into(), home: self.home.clone() };
        Running::start("dialog helper", move |events, cancel| {
            if let Some(code) = watch.run(words, cancel) {
                events.send(code);
            }
        })
    }
}

#[derive(Clone)]
struct Watch {
    plugin: Arc<Plugin>,
    home: Home,
}

impl Watch {
    fn run(&self, words: DialogWords, cancel: &Cancel) -> Option<&'static str> {
        let question = DialogQuestion::Watch(words);
        loop {
            let on_news = &mut |news: DialogNews| {
                if news == DialogNews::Opened {
                    self.send_folders();
                }
            };
            match self.plugin.call::<_, ()>(&question, SILENCE, &|| cancel.is_stopped(), on_news) {
                Err(PluginError::Stopped) => return None,
                // The next question starts it again, but not forever.
                Err(PluginError::Broken | PluginError::TooSlow) => {}
                Err(error) => return Some(error.code()),
                Ok(()) => return Some("ended"),
            }
        }
    }

    /// Asks which folders there are now. On its own thread, because what comes from the plugin must not wait.
    fn send_folders(&self) {
        let watch = self.clone();
        // Without a thread or an answer, the list shows what it had before.
        let _ = thread::Builder::new().name("dialog folders".into()).spawn(move || {
            let folders = watch.home.recent_folders(MOST_FOLDERS);
            let nothing = &mut |_: ()| ();
            let _ = watch.plugin.call::<_, ()>(&DialogQuestion::Folders(folders), SILENCE, &|| false, nothing);
        });
    }
}

#[cfg(test)]
#[path = "../tests/unit/dialogs.rs"]
mod tests;
