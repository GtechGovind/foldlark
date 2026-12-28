//! Text and details of documents, photos and music, read by the parts of Windows and other programs that know them.
//!
//! Such a part may hang or crash. It runs in a second process of this program, so only the one file is lost.

mod details;
mod filter;

use std::{
    io,
    path::{Path, PathBuf},
    sync::{PoisonError, RwLock},
    time::Duration,
};

use backend_core::search::{Detail, Media};
use backend_system::{folders::long_path, media::PreviewFile};
use plugin_api::{Plugin, PluginError, serve};
use serde::{Deserialize, Serialize};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

/// The second argument that makes this program the second process.
pub const HELPER: &str = "documents";
/// A document that takes longer is passed over.
const LIMIT: Duration = Duration::from_secs(10);
/// Files that only a filter can read. All others are looked at as they are.
const ENDINGS: [&str; 17] = [
    "pdf", "doc", "docx", "docm", "dot", "dotx", "xls", "xlsx", "xlsm", "ppt", "pptx", "pptm", "odt", "ods", "odp",
    "rtf", "one",
];

#[derive(Serialize, Deserialize)]
enum Question {
    Text(PathBuf),
    Details(PathBuf),
}

#[derive(Serialize, Deserialize)]
enum Answer {
    Text(String),
    Details(Vec<(Detail, String)>),
}

/// Whether the text of a file with this name comes from a filter.
pub fn is_document(name: &str) -> bool {
    let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
    ENDINGS.iter().any(|own| own.eq_ignore_ascii_case(ending))
}

/// Whether a file with this name may say something about itself.
pub fn has_details(name: &str) -> bool {
    is_document(name) || Media::of(name).is_some()
}

/// The main process's side. The second one starts with the first question.
pub struct Documents(RwLock<Plugin>);

impl Documents {
    pub fn new() -> Self {
        Self(RwLock::new(helper()))
    }

    /// `None` when it cannot be read or takes too long.
    pub fn text(&self, path: &Path, is_stopped: &dyn Fn() -> bool) -> Option<String> {
        match self.ask(&Question::Text(path.into()), is_stopped)? {
            Answer::Text(text) => Some(text),
            Answer::Details(_) => None,
        }
    }

    pub fn details(&self, path: &Path, is_stopped: &dyn Fn() -> bool) -> Option<Vec<(Detail, String)>> {
        match self.ask(&Question::Details(path.into()), is_stopped)? {
            Answer::Details(details) => Some(details),
            Answer::Text(_) => None,
        }
    }

    fn ask(&self, question: &Question, is_stopped: &dyn Fn() -> bool) -> Option<Answer> {
        let ask = |plugin: &Plugin| plugin.call(question, LIMIT, is_stopped, &mut |(): ()| ());
        let first = ask(&self.0.read().unwrap_or_else(PoisonError::into_inner));
        if !matches!(first, Err(PluginError::Broken | PluginError::GaveUp)) {
            return first.ok();
        }
        // Another file may have ended the process. This one gets a new one for itself alone.
        let mut plugin = self.0.write().unwrap_or_else(PoisonError::into_inner);
        *plugin = helper();
        ask(&plugin).ok()
    }
}

fn helper() -> Plugin {
    // It gets no folder for logs, because the file of this process is open already.
    let own = std::env::current_exe().unwrap_or_default();
    Plugin::at(own, vec!["".into(), HELPER.into()])
}

/// The second process: answers until the first one is gone or asks nothing for a minute.
pub fn run() -> io::Result<()> {
    serve("text-index-documents", |question: Question, _| {
        // SAFETY: each answer has a thread of its own, and everything made on it is gone before it is told so.
        let has_begun = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let answer = answer(&question);
        if has_begun {
            // SAFETY: as above.
            unsafe { CoUninitialize() };
        }
        answer
    })
}

fn answer(question: &Question) -> Result<Answer, &'static str> {
    let (Question::Text(path) | Question::Details(path)) = question;
    // This also refuses a file that is only in the cloud, before anything could download it.
    let path = long_path(path).map_err(|error| error.code())?;
    drop(PreviewFile::open(&path).map_err(|error| error.code())?);
    match question {
        Question::Text(path) => filter::text_of(path).map(Answer::Text),
        Question::Details(path) => details::details_of(path).map(Answer::Details),
    }
}
