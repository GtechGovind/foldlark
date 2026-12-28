//! Words for what the box shows: names of Settings pages, reasons and dates.

use std::{ops::Range, time::SystemTime};

use backend_core::{
    actions::Needs,
    search::{Mistake, Words, small_letter},
};
use gpui::SharedString;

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

/// Explains what cannot be understood in a search.
pub fn mistake(words: &Words, unknown_tag: Option<&str>) -> Option<SharedString> {
    Some(match (words.mistake(), unknown_tag) {
        (Some(Mistake::Size), _) => t("search.mistake.size").into(),
        (Some(Mistake::Date), _) => t("search.mistake.date").into(),
        (Some(Mistake::Pattern), _) => t("search.mistake.pattern").into(),
        (Some(Mistake::Filter(name)), _) => t_with("search.mistake.filter", name).into(),
        (None, Some(tag)) => t_with("search.mistake.tag", tag).into(),
        (None, None) => return None,
    })
}

/// The text key for why a command cannot run now.
#[rustfmt::skip]
pub fn reason_key(needs: Needs) -> &'static str {
    key_for!(needs.code(), "blocked",
        "nothing_selected" "not_one_selected" "not_in_folder" "not_in_recycle_bin" "not_in_cloud" "nothing_to_paste"
        "nothing_copied" "nothing_behind" "nothing_ahead" "at_the_top" "not_split" "not_a_folder" "not_two"
        "nothing_to_undo" "nothing_to_redo" "no_closed_tab" "nothing_to_bring_back" "no_such_pin" "no_workspace"
        "in_archive" "on_a_server" "read_only_archive" "no_archive" "private_window")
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
#[path = "../../tests/unit/search/words.rs"]
mod tests;
