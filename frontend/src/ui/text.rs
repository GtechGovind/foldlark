//! Every text the user reads, from `assets/languages`.

use std::path::Path;

use backend_core::actions::{Keys, Press};

use super::language;

/// The text for `key`. A missing one shows its key, and a test fails.
pub fn t(key: &'static str) -> &'static str {
    language::text(key).unwrap_or(key)
}

/// Like [`t`], with `{}` replaced by `value`, such as "3 items".
pub fn t_with(key: &'static str, value: impl std::fmt::Display) -> String {
    t(key).replacen("{}", &value.to_string(), 1)
}

/// A text with two values, each in its own gap. The first may hold "{}" itself, as names of files can.
pub fn t_with_both(key: &'static str, first: impl std::fmt::Display, second: impl std::fmt::Display) -> String {
    let text = t(key);
    let (before, after) = text.split_once("{}").unwrap_or((text, ""));
    format!("{before}{first}{}", after.replacen("{}", &second.to_string(), 1))
}

/// The last part of a path, or all of it for a drive or network folder.
pub fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// A path that takes several lines breaks between its folders, not within a name. For showing only: it holds signs
/// without a width.
pub fn path_in_lines(path: &Path) -> String {
    path.display().to_string().replace('\\', "\\\u{200b}")
}

/// A number with its thousands apart, such as "100,000".
pub fn number(number: usize) -> String {
    let between = t("window.number.thousands");
    let digits = number.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push_str(between);
        }
        text.push(digit);
    }
    text
}

/// Such as "1 file" or "1,200 files". Each language has its own text for one.
pub fn counted(count: usize, one: &'static str, many: &'static str) -> String {
    if count == 1 { t(one).into() } else { t_with(many, number(count)) }
}

/// A size as Windows counts it, such as "1.4 MB".
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["window.size.kb", "window.size.mb", "window.size.gb", "window.size.tb", "window.size.pb"];
    match bytes {
        1 => return t("window.size.byte").into(),
        ..1024 => return t_with("window.size.bytes", bytes),
        _ => {}
    }
    let mut value = bytes as f64 / 1024.;
    let mut unit = 0;
    // From 999.5 on it would be shown as 1000.
    while value >= 999.5 && unit + 1 < UNITS.len() {
        value /= 1024.;
        unit += 1;
    }
    let digits = usize::from(value < 9.95);
    t_with(UNITS[unit], decimal(value, digits))
}

/// Such as "1.4", with the sign that the language puts in between.
pub fn decimal(value: f64, digits: usize) -> String {
    format!("{value:.digits$}").replace('.', t("window.number.decimal"))
}

/// A shortcut as people write it, such as "Ctrl Shift P" or "Ctrl K, Ctrl S".
pub fn shortcut(keys: &Keys) -> String {
    keys.presses().map(press).collect::<Vec<_>>().join(", ")
}

pub fn press(press: &Press) -> String {
    press_parts(press).join(" ")
}

/// Each key of a press by its name.
pub fn press_parts(press: &Press) -> Vec<String> {
    let held = [(press.ctrl, "window.key.ctrl"), (press.alt, "window.key.alt"), (press.shift, "window.key.shift")];
    let mut parts: Vec<String> = held.iter().filter(|(held, _)| *held).map(|(_, key)| t(key).to_string()).collect();
    parts.push(match press.key.as_str() {
        "left" => t("window.key.left").into(),
        "right" => t("window.key.right").into(),
        "up" => t("window.key.up").into(),
        "down" => t("window.key.down").into(),
        "end" => t("window.key.end").into(),
        "insert" => t("window.key.insert").into(),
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
    parts
}

#[cfg(test)]
#[path = "../../tests/unit/ui/text.rs"]
mod tests;
