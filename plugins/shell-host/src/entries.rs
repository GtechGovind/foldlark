//! Reads a menu that an add-on filled, and makes clean entries of it.

use plugin_api::shell::{Choice, Entry};
use windows::{
    Win32::UI::WindowsAndMessaging::{
        GetMenuItemCount, GetMenuItemInfoW, HMENU, MENUITEMINFOW, MFS_CHECKED, MFS_DISABLED, MFT_SEPARATOR,
        MIIM_BITMAP, MIIM_CHECKMARKS, MIIM_FTYPE, MIIM_ID, MIIM_STATE, MIIM_STRING, MIIM_SUBMENU,
    },
    core::PWSTR,
};

use crate::pictures::from_menu;

/// More is no menu any more. This also ends a menu that contains itself.
const MOST_ENTRIES: usize = 100;
const MOST_LEVELS: usize = 4;
const LONGEST_LABEL: usize = 200;

/// The entries of `menu`. `fill` is called for each list below, because many are only filled when they open.
///
/// `choice` makes what an entry stands for, from its number and label.
pub fn read(menu: HMENU, fill: &dyn Fn(HMENU, usize), choice: &dyn Fn(u32, &str) -> Choice) -> Vec<Entry> {
    read_level(menu, 0, fill, choice)
}

fn read_level(
    menu: HMENU,
    level: usize,
    fill: &dyn Fn(HMENU, usize),
    choice: &dyn Fn(u32, &str) -> Choice,
) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut starts_group = false;
    // SAFETY: the menu is alive. A wrong one gives -1.
    let count = usize::try_from(unsafe { GetMenuItemCount(Some(menu)) }).unwrap_or(0);
    for at in 0..count.min(MOST_ENTRIES) {
        let mut text = [0; 1024];
        let mut info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_STRING | MIIM_BITMAP | MIIM_CHECKMARKS,
            dwTypeData: PWSTR(text.as_mut_ptr()),
            cch: text.len() as u32,
            ..Default::default()
        };
        // SAFETY: `info` has its size set, and `text` has the room it says.
        if unsafe { GetMenuItemInfoW(menu, at as u32, true, &mut info) }.is_err() {
            continue;
        }
        if info.fType.contains(MFT_SEPARATOR) {
            starts_group = !entries.is_empty();
            continue;
        }
        let length = text.iter().position(|unit| *unit == 0).unwrap_or(text.len());
        // An entry that its program draws itself has no text we could show.
        let Some(label) = clean(&String::from_utf16_lossy(&text[..length])) else { continue };
        let below = if info.hSubMenu.is_invalid() || level + 1 == MOST_LEVELS {
            Vec::new()
        } else {
            fill(info.hSubMenu, at);
            read_level(info.hSubMenu, level + 1, fill, choice)
        };
        if below.is_empty() && !info.hSubMenu.is_invalid() {
            continue;
        }
        entries.push(Entry {
            icon: from_menu(info.hbmpItem).or_else(|| from_menu(info.hbmpUnchecked)),
            // Greyed out and disabled are two marks, and one is enough.
            is_blocked: info.fState.0 & MFS_DISABLED.0 != 0,
            is_checked: info.fState.contains(MFS_CHECKED),
            starts_group: std::mem::take(&mut starts_group),
            below,
            choice: choice(info.wID, &label),
            label,
        });
    }
    entries
}

/// A label without the marks for the keyboard and the shortcut behind it. `None` when nothing is left.
pub fn clean(label: &str) -> Option<String> {
    let label = label.split('\t').next()?;
    // Japanese and Chinese programs write the letter behind the words: "Copy(&C)".
    let label = match label.rfind("(&") {
        Some(at) if label[at..].chars().count() == 4 && label.ends_with(')') => &label[..at],
        _ => label,
    };
    let mut plain = String::new();
    let mut letters = label.chars().peekable();
    while let Some(letter) = letters.next() {
        // Two of them stand for a real one.
        if letter != '&' || letters.next_if_eq(&'&').is_some() {
            plain.push(if letter.is_control() { ' ' } else { letter });
        }
    }
    let plain: String = plain.trim().chars().take(LONGEST_LABEL).collect();
    (!plain.is_empty()).then_some(plain)
}

/// The entry with this number and label, also in the lists below.
///
/// Numbers may be given anew each time, so the label decides when they do not fit.
pub fn find<'a>(entries: &'a [Entry], number: u32, label: &str) -> Option<&'a Entry> {
    let numbers = |entry: &Entry| matches!(entry.choice, Choice::Classic { number: other, .. } if other == number);
    let all = all(entries);
    let exact = all.iter().find(|entry| numbers(entry) && entry.label == label);
    exact.or_else(|| all.iter().find(|entry| entry.label == label)).copied().filter(|entry| !entry.is_blocked)
}

/// Everything that does something, without the lists themselves.
fn all(entries: &[Entry]) -> Vec<&Entry> {
    entries.iter().flat_map(|entry| if entry.below.is_empty() { vec![entry] } else { all(&entry.below) }).collect()
}

#[cfg(test)]
#[path = "../tests/unit/entries.rs"]
mod tests;
