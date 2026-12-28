//! Every text the user reads, from `assets/languages`.

use std::{collections::HashMap, sync::OnceLock};

use backend_core::actions::Shortcut;

/// Each part of the screen has its own file, so they are easy to find and translate.
const ENGLISH: [&str; 14] = [
    include_str!("../../../assets/languages/en-actions.json"),
    include_str!("../../../assets/languages/en-window.json"),
    include_str!("../../../assets/languages/en-files.json"),
    include_str!("../../../assets/languages/en-transfers.json"),
    include_str!("../../../assets/languages/en-search.json"),
    include_str!("../../../assets/languages/en-home.json"),
    include_str!("../../../assets/languages/en-preview.json"),
    include_str!("../../../assets/languages/en-menus.json"),
    include_str!("../../../assets/languages/en-settings.json"),
    include_str!("../../../assets/languages/en-tools.json"),
    include_str!("../../../assets/languages/en-properties.json"),
    include_str!("../../../assets/languages/en-safety.json"),
    include_str!("../../../assets/languages/en-sharing.json"),
    include_str!("../../../assets/languages/en-servers.json"),
];

/// The text for `key`. A missing one shows its key, and a test fails.
pub fn t(key: &'static str) -> &'static str {
    texts().get(key).map_or(key, String::as_str)
}

/// Like [`t`], with `{}` replaced by `value`, such as "3 items".
pub fn t_with(key: &'static str, value: impl std::fmt::Display) -> String {
    t(key).replacen("{}", &value.to_string(), 1)
}

/// A number with commas, such as "100,000".
pub fn number(number: usize) -> String {
    let digits = number.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// A size as Windows counts it, such as "1.4 MB".
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["window.size.kb", "window.size.mb", "window.size.gb", "window.size.tb", "window.size.pb"];
    if bytes < 1024 {
        return t_with("window.size.bytes", bytes);
    }
    let mut value = bytes as f64 / 1024.;
    let mut unit = 0;
    // From 999.5 on it would be shown as 1000.
    while value >= 999.5 && unit + 1 < UNITS.len() {
        value /= 1024.;
        unit += 1;
    }
    let digits = usize::from(value < 9.95);
    t_with(UNITS[unit], format_args!("{value:.digits$}"))
}

/// A shortcut as people write it, such as "Ctrl Shift P".
pub fn shortcut(shortcut: &Shortcut) -> String {
    let held =
        [(shortcut.ctrl, "window.key.ctrl"), (shortcut.alt, "window.key.alt"), (shortcut.shift, "window.key.shift")];
    let mut parts: Vec<String> = held.iter().filter(|(held, _)| *held).map(|(_, key)| t(key).to_string()).collect();
    parts.push(match shortcut.key {
        "left" => t("window.key.left").into(),
        "right" => t("window.key.right").into(),
        "up" => t("window.key.up").into(),
        "enter" => t("window.key.enter").into(),
        "space" => t("window.key.space").into(),
        "backspace" => t("window.key.backspace").into(),
        "delete" => t("window.key.delete").into(),
        "escape" => t("window.key.escape").into(),
        "home" => t("window.key.home").into(),
        "tab" => t("window.key.tab").into(),
        "pageup" => t("window.key.pageup").into(),
        "pagedown" => t("window.key.pagedown").into(),
        key => key.to_uppercase(),
    });
    parts.join(" ")
}

fn texts() -> &'static HashMap<String, String> {
    static TEXTS: OnceLock<HashMap<String, String>> = OnceLock::new();
    TEXTS.get_or_init(|| {
        // The files are part of the program and a test reads them all, so an error cannot reach the user.
        ENGLISH.iter().filter_map(|file| serde_json::from_str::<HashMap<String, String>>(file).ok()).flatten().collect()
    })
}

#[cfg(test)]
#[path = "../../tests/unit/ui/text.rs"]
mod tests;
