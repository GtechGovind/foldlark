//! Words for what the box shows: names of Settings pages, reasons, shortcuts, sizes and dates.

use std::{ops::Range, time::SystemTime};

use backend_core::{
    actions::{Needs, Shortcut},
    search::small_letter,
};

use crate::ui::text::{t, t_with};

/// Finds the text key for a code. A test checks that none is missing.
macro_rules! key_for {
    ($code:expr, $area:literal, $($known:literal)*) => {
        match $code {
            $($known => concat!("search.", $area, ".", $known),)*
            other => other,
        }
    };
}

/// The name of a page of Windows Settings.
#[rustfmt::skip]
pub fn page_name(code: &'static str) -> &'static str {
    t(key_for!(code, "page",
        "about" "apps" "background" "bluetooth" "camera_privacy" "clipboard" "colors" "date_time" "default_apps"
        "display" "ethernet" "keyboard" "language" "lock_screen" "microphone_privacy" "mouse" "network" "night_light"
        "notifications" "power" "printers" "sign_in" "sound" "startup_apps" "storage" "taskbar" "themes" "update"
        "vpn" "wifi"))
}

/// The text key for why a command cannot run now.
#[rustfmt::skip]
pub fn reason_key(needs: Needs) -> &'static str {
    key_for!(needs.code(), "blocked",
        "nothing_selected" "not_one_selected" "not_in_folder" "not_in_recycle_bin" "nothing_to_paste" "nothing_behind"
        "nothing_ahead" "at_the_top" "not_split" "not_a_folder" "nothing_to_undo" "nothing_to_redo")
}

/// Such as "Ctrl Shift N".
pub fn shortcut(keys: &Shortcut<'static>) -> String {
    let held = [(keys.ctrl, "search.key.ctrl"), (keys.alt, "search.key.alt"), (keys.shift, "search.key.shift")];
    let mut text: String = held.into_iter().filter(|(on, _)| *on).flat_map(|(_, key)| [t(key), " "]).collect();
    #[rustfmt::skip]
    let key = key_for!(keys.key, "key",
        "delete" "enter" "escape" "home" "left" "pagedown" "pageup" "right" "space" "tab" "up");
    if key == keys.key {
        text.push_str(&key.to_uppercase())
    } else {
        text.push_str(t(key))
    }
    text
}

/// Such as "64 KB".
pub fn size(bytes: u64) -> String {
    let units = ["search.size.kb", "search.size.mb", "search.size.gb", "search.size.tb"];
    if bytes < 1024 {
        return t_with("search.size.bytes", bytes);
    }
    let (mut value, mut unit) = (bytes as f64 / 1024.0, 0);
    // What would be written as 1024 is one of the next unit.
    while value >= 1023.5 && unit + 1 < units.len() {
        value /= 1024.0;
        unit += 1;
    }
    let digits = usize::from(value < 9.95 && unit > 0);
    t_with(units[unit], format_args!("{value:.digits$}"))
}

/// Such as "changed 2 hours ago".
pub fn changed(modified: SystemTime, now: SystemTime) -> String {
    let minutes = now.duration_since(modified).map_or(0, |age| age.as_secs() / 60);
    let steps = [
        (525_600, "search.changed.year", "search.changed.years"),
        (43_200, "search.changed.month", "search.changed.months"),
        (1_440, "search.changed.day", "search.changed.days"),
        (60, "search.changed.hour", "search.changed.hours"),
        (1, "search.changed.minute", "search.changed.minutes"),
    ];
    match steps.iter().find(|(step, ..)| minutes >= *step) {
        Some((step, one, _)) if minutes / step == 1 => t(one).into(),
        Some((step, _, many)) => t_with(many, minutes / step),
        None => t("search.changed.now").into(),
    }
}

/// The parts of `name` that match what was typed, in order and apart from each other.
pub fn marks(name: &str, typed: &str) -> Vec<Range<usize>> {
    let letters: Vec<(usize, char)> = name.char_indices().map(|(at, letter)| (at, small_letter(letter))).collect();
    let end = |at: usize| letters.get(at).map_or(name.len(), |(start, _)| *start);
    let mut parts: Vec<Range<usize>> = Vec::new();
    for word in typed.split_whitespace() {
        let word: Vec<char> = word.chars().map(small_letter).collect();
        let fits = |at: &usize| letters[*at..].iter().map(|(_, letter)| letter).take(word.len()).eq(&word);
        let starts =
            |at: &usize| *at == 0 || letters[*at - 1].1.is_ascii() && !letters[*at - 1].1.is_ascii_alphanumeric();
        let mut places = (0..letters.len()).filter(fits);
        let first = places.clone().next();
        // The start of a word is what made the name a good result.
        if let Some(at) = places.find(starts).or(first) {
            parts.push(end(at)..end(at + word.len()));
        }
    }
    parts.sort_unstable_by_key(|part| part.start);
    parts.dedup_by(|next, before| {
        let touches = next.start <= before.end;
        if touches {
            before.end = before.end.max(next.end);
        }
        touches
    });
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use backend_core::actions::ACTIONS;
    use backend_engine::search::SETTINGS_PAGES;
    use std::time::Duration;

    #[test]
    fn every_page_reason_and_key_has_a_text() {
        for page in SETTINGS_PAGES {
            let name = page_name(page.code);
            assert!(name != page.code && !name.starts_with("search."), "{}", page.code);
        }
        for need in ACTIONS.iter().flat_map(|action| action.needs) {
            assert!(t(reason_key(*need)).contains(' '), "{need:?}");
        }
        for keys in ACTIONS.iter().filter_map(|action| action.shortcut) {
            assert!(!shortcut(&keys).contains("search."), "{keys:?}");
        }
        let keys = Shortcut { ctrl: true, alt: false, shift: true, key: "pageup" };
        assert_eq!(shortcut(&keys), "Ctrl Shift Page Up");
        assert_eq!(shortcut(&Shortcut { shift: false, key: "k", ..keys }), "Ctrl K");
    }

    #[test]
    fn sizes_and_dates_are_short() {
        assert_eq!(size(512), "512 bytes");
        assert_eq!(size(64 * 1024), "64 KB");
        assert_eq!(size(1024 * 1024 - 1), "1.0 MB");
        assert_eq!(size(5_500_000_000), "5.1 GB");
        let now = SystemTime::now();
        let ago = |minutes: u64| changed(now - Duration::from_secs(minutes * 60), now);
        assert_eq!(ago(0), "changed just now");
        assert_eq!(ago(60), "changed 1 hour ago");
        assert_eq!(ago(3 * 1_440), "changed 3 days ago");
        assert_eq!(changed(now + Duration::from_secs(9), now), "changed just now");
    }

    #[test]
    fn the_matching_letters_are_marked() {
        let marked =
            |name: &'static str, typed| marks(name, typed).into_iter().map(|part| &name[part]).collect::<Vec<_>>();
        assert_eq!(marked("Annual report.pdf", "rep AN"), ["An", "rep"]);
        assert_eq!(marked("xreport Report", "report"), ["Report"], "the start of a word comes first");
        assert_eq!(marked("Годовой ОТЧЁТ.pdf", "отч"), ["ОТЧ"]);
        assert_eq!(marked("report", "repo port"), ["report"]);
        assert_eq!(marked("report", "x"), [""; 0]);
    }
}
