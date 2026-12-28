//! Commands of the newer kind: a class that says its name, its icon and whether it fits.

use plugin_api::shell::{Choice, Entry, Target};
use windows::{
    Win32::{
        System::Com::{CLSCTX_ALL, CoCreateInstance},
        UI::Shell::{
            ECF_HASSUBCOMMANDS, ECF_ISSEPARATOR, ECS_CHECKED, ECS_DISABLED, ECS_HIDDEN, IExplorerCommand,
            IShellItemArray,
        },
    },
    core::{GUID, PWSTR},
};

use crate::{
    add_ons::{braces, parse},
    entries::clean,
    files::Files,
    pictures::{full_text, icon_at},
};

const MOST_ENTRIES: usize = 50;
const MOST_LEVELS: usize = 3;

pub fn entries(class: &GUID, files: &Files) -> Result<Vec<Entry>, &'static str> {
    let list = files.list().map_err(|_| "not_found")?;
    let command = create(class)?;
    Ok(entry(&command, &list, &braces(class), &mut Vec::new()).into_iter().collect())
}

/// Runs the command at the end of `way`, if it still has the same name.
pub fn run(class: &str, target: &Target, way: &[usize], label: &str) -> Result<(), &'static str> {
    let list = Files::of(target).and_then(|files| files.list()).map_err(|_| "not_found")?;
    let mut command = create(&parse(class).ok_or("no_add_on")?)?;
    for at in way {
        command = below(&command).into_iter().nth(*at).ok_or("changed")?;
    }
    if name(&command, &list).as_deref() != Some(label) {
        return Err("changed");
    }
    // SAFETY: the command and the list live through the call.
    unsafe { command.Invoke(&list, None) }.map_err(|error| crate::reason(&error))
}

fn create(class: &GUID) -> Result<IExplorerCommand, &'static str> {
    // SAFETY: this thread is ready for objects of Windows.
    unsafe { CoCreateInstance(class, None, CLSCTX_ALL) }.map_err(|_| "no_add_on")
}

/// `None` when it does not fit these files.
fn entry(command: &IExplorerCommand, files: &IShellItemArray, class: &str, way: &mut Vec<usize>) -> Option<Entry> {
    // SAFETY: the command and the files are alive. A command that does not say its state is there.
    let state = unsafe { command.GetState(files, true) }.unwrap_or(0);
    let label = name(command, files)?;
    if state & ECS_HIDDEN.0 as u32 != 0 {
        return None;
    }
    // SAFETY: as above.
    let flags = unsafe { command.GetFlags() }.unwrap_or(0);
    let mut inside = Vec::new();
    if flags & ECF_HASSUBCOMMANDS.0 as u32 != 0 {
        if way.len() + 1 >= MOST_LEVELS {
            return None;
        }
        let mut starts_group = false;
        for (at, command) in below(command).iter().enumerate() {
            // SAFETY: as above.
            if unsafe { command.GetFlags() }.is_ok_and(|flags| flags & ECF_ISSEPARATOR.0 as u32 != 0) {
                starts_group = !inside.is_empty();
                continue;
            }
            way.push(at);
            if let Some(entry) = entry(command, files, class, way) {
                inside.push(Entry { starts_group: std::mem::take(&mut starts_group), ..entry });
            }
            way.pop();
        }
        if inside.is_empty() {
            return None;
        }
    }
    // SAFETY: as above.
    let icon = unsafe { command.GetIcon(files) }.ok().and_then(text);
    Some(Entry {
        icon: icon.and_then(|place| icon_at(&place)),
        is_blocked: state & ECS_DISABLED.0 as u32 != 0,
        is_checked: state & ECS_CHECKED.0 as u32 != 0,
        starts_group: false,
        below: inside,
        choice: Choice::Command { class: class.into(), way: way.clone(), label: label.clone() },
        label,
    })
}

fn below(command: &IExplorerCommand) -> Vec<IExplorerCommand> {
    // SAFETY: the command is alive.
    let Ok(list) = (unsafe { command.EnumSubCommands() }) else { return Vec::new() };
    let next = || {
        let mut next = [None];
        // SAFETY: `next` has room for the one command that is asked for.
        unsafe { list.Next(&mut next, None) }.ok().ok()?;
        next[0].take()
    };
    std::iter::from_fn(next).take(MOST_ENTRIES).collect()
}

fn name(command: &IExplorerCommand, files: &IShellItemArray) -> Option<String> {
    // SAFETY: the command and the files are alive.
    let name = text(unsafe { command.GetTitle(files) }.ok()?)?;
    clean(&full_text(&name))
}

/// Copies text that an add-on allocated for us, and frees the original.
fn text(text: PWSTR) -> Option<String> {
    let text = backend_system::operations::take_text(text);
    (!text.is_empty()).then(|| text.to_string_lossy().into_owned())
}

#[cfg(test)]
#[path = "../tests/unit/command.rs"]
mod tests;
