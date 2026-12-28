//! Saves what Home remembers between two starts.

use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rusqlite::{Row, Transaction, params};

use super::{Store, StoreError};
use crate::{
    home::{AppUse, Never, NeverSuggest, Use, UseAction},
    items::{ItemKind, ItemPath},
};

/// Our own history goes back this far. The ranking counts 30 days and calls the rest "earlier".
const KEEP_USES: Duration = Duration::from_secs(90 * 24 * 60 * 60);
/// The newest uses that are read. More would only make Home slower.
const MOST_USES: u32 = 20_000;

/// The latest start wins, and a name that is not known now does not remove the one we had.
const ADD_APP: &str = "INSERT INTO home_apps (id, name, used) VALUES (?1, ?2, ?3)
    ON CONFLICT (id) DO UPDATE SET
        name = iif(excluded.name = '', name, excluded.name),
        used = max(coalesce(used, 0), coalesce(excluded.used, 0))";

/// A pin, and the group the user put it in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedPin {
    pub path: ItemPath,
    pub kind: ItemKind,
    pub group: Option<String>,
}

/// What Home remembers between two starts.
#[derive(Debug, Default)]
pub struct SavedHome {
    /// What the user opened in this app.
    pub history: Vec<Use>,
    /// What Windows knew the last time we asked, so Home can be drawn before asking again.
    pub windows_recent: Vec<Use>,
    /// Apps with their names.
    pub apps: Vec<(AppUse, String)>,
    pub pins: Vec<SavedPin>,
    pub never: NeverSuggest,
}

impl Store {
    /// Everything Home remembers.
    pub fn home(&self) -> Result<SavedHome, StoreError> {
        let mut home = SavedHome::default();
        let connection = self.connection();
        let mut uses = connection
            .prepare("SELECT path, folder, edited, time, from_windows FROM home_uses ORDER BY time DESC LIMIT ?1")?;
        let mut rows = uses.query([MOST_USES])?;
        while let Some(row) = rows.next()? {
            let action = if row.get(2)? { UseAction::Edited } else { UseAction::Opened };
            let one =
                Use { path: path(row, 0)?, kind: kind(row, 1)?, action, time: from_seconds(row.get(3)?), app: None };
            if row.get(4)? { &mut home.windows_recent } else { &mut home.history }.push(one);
        }
        let mut apps = connection.prepare("SELECT id, name, used FROM home_apps")?;
        let apps = apps.query_map([], |row| {
            let used = row.get::<_, Option<i64>>(2)?.map(from_seconds);
            Ok((AppUse { id: row.get(0)?, last_used: used }, row.get(1)?))
        })?;
        home.apps = apps.collect::<Result<_, _>>()?;
        let mut pins = connection.prepare("SELECT path, folder, in_group FROM home_pins ORDER BY rowid")?;
        let pins =
            pins.query_map([], |row| Ok(SavedPin { path: path(row, 0)?, kind: kind(row, 1)?, group: row.get(2)? }))?;
        home.pins = pins.collect::<Result<_, _>>()?;
        let mut never = connection.prepare("SELECT kind, what FROM home_never ORDER BY rowid")?;
        for rule in never.query_map([], read_rule)? {
            home.never.add(rule?);
        }
        Ok(home)
    }

    /// Adds one use to our own history and forgets very old ones.
    pub fn add_use(&self, one: &Use) -> Result<(), StoreError> {
        self.write(|change| {
            let oldest = one.time.checked_sub(KEEP_USES).unwrap_or(UNIX_EPOCH);
            change.execute("DELETE FROM home_uses WHERE from_windows = 0 AND time < ?1", [seconds(oldest)])?;
            insert_uses(change, std::slice::from_ref(one), false)
        })
    }

    /// Remembers when an app was last started from here.
    pub fn add_app_start(&self, id: &str, name: &str, time: SystemTime) -> Result<(), StoreError> {
        self.write(|change| change.execute(ADD_APP, params![id, name, seconds(time)]).map(drop))
    }

    /// Replaces what Windows knew before. Apps started from here since `asked` stay, because `apps` may miss them.
    pub fn save_windows_uses(
        &self,
        uses: &[Use],
        apps: &[(AppUse, String)],
        asked: SystemTime,
    ) -> Result<(), StoreError> {
        self.write(|change| {
            change.execute("DELETE FROM home_uses WHERE from_windows = 1", [])?;
            change.execute("DELETE FROM home_apps WHERE used IS NULL OR used < ?1", [seconds(asked)])?;
            insert_uses(change, uses, true)?;
            let mut add = change.prepare(ADD_APP)?;
            apps.iter()
                .try_for_each(|(app, name)| add.execute(params![app.id, name, app.last_used.map(seconds)]).map(drop))
        })
    }

    /// Replaces all pins and all "never suggest" rules.
    pub fn save_home_choices(&self, pins: &[SavedPin], never: &NeverSuggest) -> Result<(), StoreError> {
        self.write(|change| {
            change.execute_batch("DELETE FROM home_pins; DELETE FROM home_never;")?;
            let mut add = change.prepare("INSERT INTO home_pins (path, folder, in_group) VALUES (?1, ?2, ?3)")?;
            for pin in pins {
                add.execute(params![bytes(&pin.path), pin.kind == ItemKind::Folder, pin.group])?;
            }
            let mut add = change.prepare("INSERT INTO home_never (kind, what) VALUES (?1, ?2)")?;
            for rule in never.rules() {
                let (kind, what) = match rule {
                    Never::Item(path) => ("item", bytes(path)),
                    Never::Folder(path) => ("folder", bytes(path)),
                    Never::App(id) => ("app", bytes(Path::new(id))),
                    Never::FileType(ending) => ("type", bytes(Path::new(ending))),
                };
                add.execute(params![kind, what])?;
            }
            Ok(())
        })
    }
}

fn insert_uses(change: &Transaction, uses: &[Use], from_windows: bool) -> rusqlite::Result<()> {
    let mut add = change
        .prepare("INSERT INTO home_uses (path, folder, edited, time, from_windows) VALUES (?1, ?2, ?3, ?4, ?5)")?;
    uses.iter().try_for_each(|one| {
        let (folder, edited) = (one.kind == ItemKind::Folder, one.action == UseAction::Edited);
        add.execute(params![bytes(&one.path), folder, edited, seconds(one.time), from_windows]).map(drop)
    })
}

fn read_rule(row: &Row) -> rusqlite::Result<Never> {
    let what = path(row, 1)?;
    let text = || what.to_string_lossy().into_owned();
    Ok(match row.get::<_, String>(0)?.as_str() {
        "item" => Never::Item(what),
        "folder" => Never::Folder(what),
        "app" => Never::App(text()),
        "type" => Never::FileType(text()),
        // Skipping an unknown rule could show something the user hid.
        _ => return Err(rusqlite::Error::InvalidQuery),
    })
}

fn kind(row: &Row, column: usize) -> rusqlite::Result<ItemKind> {
    Ok(if row.get(column)? { ItemKind::Folder } else { ItemKind::File })
}

/// UTF-16, because a Windows name need not be valid text.
fn bytes(path: &Path) -> Vec<u8> {
    path.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect()
}

fn path(row: &Row, column: usize) -> rusqlite::Result<ItemPath> {
    let bytes: Vec<u8> = row.get(column)?;
    let units: Vec<u16> = bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    Ok(OsString::from_wide(&units).into())
}

/// Nothing we remember is older than 1970.
fn seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(i64::MAX))
}

fn from_seconds(seconds: i64) -> SystemTime {
    UNIX_EPOCH.checked_add(Duration::from_secs(seconds.unsigned_abs())).unwrap_or(UNIX_EPOCH)
}

#[cfg(test)]
#[path = "../../tests/unit/store/home.rs"]
mod tests;
