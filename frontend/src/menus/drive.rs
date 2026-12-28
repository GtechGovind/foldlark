//! The menu of a drive: opening it, taking it away, and the tools of Windows for it.

use backend_core::{
    items::ItemPath,
    navigation::{Place, Tool},
};
use backend_engine::{
    drive_tools::{DriveTool, can_format},
    shell::Verb,
};

use super::{
    items::terminal,
    more::terminal_as_admin,
    parts::going,
    rows::{Choice, Menu, Row},
};
use crate::app::Command;

/// How a drive can be taken away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaves {
    Never,
    Ejects,
    /// A network folder with a letter.
    Disconnects,
}

/// What can be done with a drive besides opening it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tools {
    None,
    /// A drive of this PC that files can be written to.
    All,
    /// The same, and BitLocker protects it.
    AllAndLock,
    /// It is locked, and nothing else works before it is unlocked.
    Unlock,
}

/// The tools of Windows for a drive with files. Each one asks in a window of its own before it changes anything.
fn drive_tools(root: &ItemPath, tools: Tools) -> Vec<Row> {
    let unlock = || Row::ask("lock", "menus.drive.unlock", Command::UnlockDrive(root.clone()));
    let manage = || Row::ask("shield", "menus.drive.bitlocker", Command::DriveTool(root.clone(), DriveTool::BitLocker));
    match tools {
        Tools::None => return Vec::new(),
        Tools::Unlock => return vec![unlock(), manage()],
        Tools::All | Tools::AllAndLock => {}
    }
    let row = |tool, icon, label| Row::ask(icon, label, Command::DriveTool(root.clone(), tool));
    let letter = root.to_str().and_then(|root| root.chars().next());
    let mut rows = vec![
        Row::ask("storage", "menus.drive.space", Command::Go(Place::Tool(Tool::Space(letter)))),
        row(DriveTool::Clean, "trash", "menus.drive.clean"),
        row(DriveTool::Optimise, "refresh", "menus.drive.optimise"),
        // Windows has the check on a page of the drive's properties.
        Row::new("check-circle", "menus.drive.check", Choice::Verb(root.clone(), Verb::Properties)),
        manage(),
    ];
    if can_format(root) {
        // Never the drive Windows runs from, as with formatting.
        if tools == Tools::AllAndLock {
            rows.push(Row::ask("lock", "menus.drive.lock", Command::LockDrive(root.clone())));
        }
        rows.push(row(DriveTool::Format, "warning", "menus.drive.format").danger());
    }
    rows
}

pub fn drive_menu(root: &ItemPath, leaves: Leaves, tools: Tools) -> Menu {
    let leave = match leaves {
        Leaves::Never => None,
        Leaves::Ejects => Some(Row::ask("eject", "menus.eject", Command::Eject(root.clone()))),
        Leaves::Disconnects => {
            let command = Command::Disconnect { root: root.clone(), force: false };
            Some(Row::ask("unplugged", "menus.disconnect", command))
        }
    };
    // Without its shortcut, which is for what is selected in the files. It tells of the drive's health, too.
    let about = Row::ask("info", "menus.properties", Command::ShowProperties(vec![root.clone()]));
    let tools = drive_tools(root, tools);
    let leave = leave.into_iter().collect();
    Menu::new(vec![going(root), vec![terminal(root, None), terminal_as_admin(root)], leave, tools, vec![about]])
}
