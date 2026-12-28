//! What the command says, from `assets/languages`.

use std::{borrow::Cow, collections::HashMap, fmt::Display, sync::LazyLock};

use backend_core::settings::Language;
use backend_system::shell::languages;

/// The files of one language. The window's file has the reasons why an action cannot run now.
macro_rules! files {
    ($language:literal) => {
        [
            include_str!(concat!("../../../assets/languages/", $language, "-command-line.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-actions.json")),
            include_str!(concat!("../../../assets/languages/", $language, "-window.json")),
        ]
    };
}

/// A terminal is in the language of Windows, so the command is too.
static TEXTS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let files = match Language::best_of(&languages()) {
        Language::German => files!("de"),
        _ => files!("en"),
    };
    files
        .iter()
        // The files are part of the program and a test reads them all, so an error cannot reach the user.
        .filter_map(|file| serde_json::from_str::<HashMap<String, String>>(file).ok())
        .flatten()
        .collect()
});

/// The text for `key`. A missing one shows its key, and a test fails.
pub fn t(key: &str) -> &str {
    TEXTS.get(key).map_or(key, String::as_str)
}

/// Like [`t`], with `{}` replaced by `value`.
pub fn t_with(key: &str, value: impl Display) -> String {
    t(key).replacen("{}", &value.to_string(), 1)
}

/// Why the app does not do something now. `code` comes from the app, which may be a newer one.
pub fn reason(code: &str) -> Cow<'static, str> {
    let key = [format!("command.not_now.{code}"), format!("window.blocked.{code}")];
    match key.iter().find_map(|key| TEXTS.get(key)) {
        Some(text) => text.into(),
        None => t_with("command.not_now", code.escape_default()).into(),
    }
}
