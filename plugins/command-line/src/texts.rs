//! What the command says, from `assets/languages`.

use std::{borrow::Cow, collections::HashMap, fmt::Display, fs, path::Path, sync::LazyLock};

use backend_core::settings::Language;
use backend_system::shell::{instance::data_folder, languages};
use serde_json::Value;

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

static TEXTS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let files = match chosen_in(&data_folder().path).unwrap_or_else(|| Language::best_of(&languages())) {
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

/// The language that the user chose in the app. `None` when it follows Windows. The file is only read: the app says when
/// it has a mistake.
fn chosen_in(data: &Path) -> Option<Language> {
    let settings: Value = serde_json::from_slice(&fs::read(data.join("settings.json")).ok()?).ok()?;
    let language = serde_json::from_value(settings.get("language")?.clone()).ok()?;
    (language != Language::Automatic).then_some(language)
}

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
