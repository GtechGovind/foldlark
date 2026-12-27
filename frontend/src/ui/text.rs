//! Every text the user reads, from `assets/languages`.

use std::{collections::HashMap, sync::OnceLock};

use backend_core::actions::Shortcut;

/// Each part of the screen has its own file, so they are easy to find and translate.
const ENGLISH: [&str; 9] = [
    include_str!("../../../assets/languages/en-actions.json"),
    include_str!("../../../assets/languages/en-window.json"),
    include_str!("../../../assets/languages/en-files.json"),
    include_str!("../../../assets/languages/en-transfers.json"),
    include_str!("../../../assets/languages/en-search.json"),
    include_str!("../../../assets/languages/en-home.json"),
    include_str!("../../../assets/languages/en-preview.json"),
    include_str!("../../../assets/languages/en-menus.json"),
    include_str!("../../../assets/languages/en-settings.json"),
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
    let digits = usize::from(value < 99.95);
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
mod tests {
    use super::*;

    #[test]
    fn numbers_and_sizes_read_well() {
        assert_eq!([0, 999, 1000, 1234567].map(number), ["0", "999", "1,000", "1,234,567"]);
        let sizes = [0, 1023, 1024, 1536, 102_400, 1_048_064, 1_500_000_000, u64::MAX].map(size);
        assert_eq!(sizes, ["0 bytes", "1023 bytes", "1.0 KB", "1.5 KB", "100 KB", "1.0 MB", "1.4 GB", "16384 PB"]);
    }

    #[test]
    fn shortcuts_read_well() {
        let back = Shortcut { ctrl: false, alt: true, shift: false, key: "left" };
        assert_eq!(shortcut(&back), "Alt Left");
        assert_eq!(shortcut(&Shortcut { ctrl: true, alt: false, shift: true, key: "p" }), "Ctrl Shift P");
    }

    #[test]
    fn every_language_file_can_be_read_and_no_key_is_there_twice() {
        let mut keys = std::collections::HashSet::new();
        for file in ENGLISH {
            for key in serde_json::from_str::<HashMap<String, String>>(file).unwrap().into_keys() {
                assert!(keys.insert(key.clone()), "{key} is there twice");
            }
        }
    }
}
