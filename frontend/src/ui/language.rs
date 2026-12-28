//! The languages of the app. Each part of the screen has its own file, so they are easy to find and translate.

use std::{cell::Cell, collections::HashMap, sync::OnceLock};

use backend_core::{
    logs::{Job, events::LANGUAGE_CHANGE},
    settings::Language,
};
use backend_engine::ease::languages;
use gpui::{App, Global};

/// The files of one language.
macro_rules! files {
    ($language:literal) => {
        [
            include_str!(concat!("../../../assets/languages/", $language, "-actions.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-window.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-files.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-transfers.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-search.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-home.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-preview.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-menus.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-settings.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-tools.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-properties.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-safety.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-sharing.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-servers.json")),
        ]
    };
}

type Files = [&'static str; 14];
type Texts = HashMap<String, String>;

const ENGLISH: Files = files!("en");
const GERMAN: Files = files!("de");

thread_local! {
    /// Only the thread of the windows shows texts, so no other thread has to know.
    static NOW: Cell<Language> = const { Cell::new(Language::English) };
}

/// The languages the user reads, as Windows lists them. Without it, "Automatic" is English.
pub struct WindowsLanguages(pub Vec<String>);

impl Global for WindowsLanguages {}

/// Uses the language of the settings from now on. Everything drawn after this is in it.
pub fn set(wanted: Language, cx: &App) {
    let new = match wanted {
        Language::Automatic => {
            cx.try_global::<WindowsLanguages>().map_or(Language::English, |all| Language::best_of(&all.0))
        }
        chosen => chosen,
    };
    if new == NOW.get() {
        return;
    }
    let job = Job::start(LANGUAGE_CHANGE);
    NOW.set(new);
    // The first text of a language takes the longest, so it counts here.
    texts(new);
    job.done(None);
}

/// For the one text that can show before the settings are read.
pub fn follow_windows() {
    NOW.set(Language::best_of(&languages()));
}

/// The language in use.
pub fn now() -> Language {
    NOW.get()
}

/// The text for a key in the language in use. English helps out, and a test fails when it has to.
pub fn text(key: &str) -> Option<&'static str> {
    [NOW.get(), Language::English].into_iter().find_map(|language| texts(language).get(key)).map(String::as_str)
}

fn texts(language: Language) -> &'static Texts {
    static ENGLISH_TEXTS: OnceLock<Texts> = OnceLock::new();
    static GERMAN_TEXTS: OnceLock<Texts> = OnceLock::new();
    match language {
        Language::German => GERMAN_TEXTS.get_or_init(|| read(&GERMAN)),
        Language::English | Language::Automatic => ENGLISH_TEXTS.get_or_init(|| read(&ENGLISH)),
    }
}

fn read(files: &Files) -> Texts {
    // The files are part of the program and a test reads them all, so an error cannot reach the user.
    files.iter().filter_map(|file| serde_json::from_str::<Texts>(file).ok()).flatten().collect()
}

#[cfg(test)]
#[path = "../../tests/unit/ui/language.rs"]
mod tests;
