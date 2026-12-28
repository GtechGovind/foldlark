//! The undo journal: every step is saved before it is done, and marked when it is done.
//!
//! An undo or redo adds steps to the operation it belongs to. Each new step points to the first step of its
//! chain (`origin`), and only the last finished step of a chain counts. So an undo that worked for some files
//! only can be repeated for the others.
//!
//! The `state` of a step is 0 when planned, 1 when done, and 2 when a later step of its chain took its place.

use super::{
    OperationError, Stamp, Step,
    rows::{from_nanos, read_path, read_stamp, read_step, step_name, target_bytes, to_bytes, to_nanos},
    undo::{Plan, ReverseStep, reverse},
};
use crate::{
    items::{ItemKind, ItemPath},
    store::{Store, StoreError, follow},
};
use rusqlite::{OptionalExtension, Transaction, params};
use std::{path::Path, time::SystemTime};

/// One entry of the undo history.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OperationId(i64);

/// One step in the journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StepId(pub(super) i64);

/// What the user did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationKind {
    Copy,
    Move,
    Rename,
    New,
    Delete,
    Restore,
    /// Two folders were made the same.
    Sync,
    /// Chosen items went into a new folder.
    Gather,
    Link,
    /// Photos and files from a camera or a phone.
    Import,
    /// Take something out of an archive.
    Extract,
    /// Make an archive.
    Pack,
    /// Change what is in an archive.
    ChangeArchive,
    Edit,
}

const KINDS: [(OperationKind, &str); 14] = [
    (OperationKind::Copy, "copy"),
    (OperationKind::Move, "move"),
    (OperationKind::Rename, "rename"),
    (OperationKind::New, "new"),
    (OperationKind::Delete, "delete"),
    (OperationKind::Restore, "restore"),
    (OperationKind::Sync, "sync"),
    (OperationKind::Gather, "gather"),
    (OperationKind::Link, "link"),
    (OperationKind::Import, "import"),
    (OperationKind::Extract, "extract"),
    (OperationKind::Pack, "pack"),
    (OperationKind::ChangeArchive, "change_archive"),
    (OperationKind::Edit, "edit"),
];

/// Whether steps take an operation back or do it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Undo,
    Redo,
}

/// One line of the undo history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: OperationId,
    pub kind: OperationKind,
    pub started: SystemTime,
    /// Finished steps, not counting undo and redo.
    pub steps: u32,
    /// The first item of the operation, to show in the list.
    pub example: ItemPath,
    /// At least one step can be undone now.
    pub can_undo: bool,
    /// At least one step can be done again now.
    pub can_redo: bool,
    /// Which came later: of two entries that were undone, the one undone last has the higher number.
    pub undone: i64,
}

/// A step that was cut off by a crash. Look at the disk, ask [`super::undo::was_done`], then mark it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutOffStep {
    pub id: StepId,
    pub step: Step,
}

/// Begins a new entry in the history. It shows up there once a step is done.
pub fn begin(store: &Store, kind: OperationKind) -> Result<OperationId, OperationError> {
    let name = KINDS.iter().find(|(known, _)| *known == kind).map(|(_, name)| *name);
    let started = to_nanos(SystemTime::now());
    Ok(store.write(|change| {
        change.execute("INSERT INTO operations (kind, started) VALUES (?1, ?2)", params![name, started])?;
        Ok(OperationId(change.last_insert_rowid()))
    })?)
}

/// Saves steps before they are done. On an error none is saved, and none may be done.
///
/// It waits for the disk once per call, so pass many steps together.
pub fn plan(store: &Store, operation: OperationId, steps: &[Step]) -> Result<Vec<StepId>, OperationError> {
    let write = |change: &Transaction| {
        let mut next = next_step(change)?;
        steps.iter().map(|step| next.save(operation, step, None, false)).collect()
    };
    Ok(store.write_to_disk(write)?)
}

/// Like [`plan`], for steps from [`undo_plan`] or [`redo_plan`].
pub fn plan_reverse(
    store: &Store,
    operation: OperationId,
    direction: Direction,
    steps: &[ReverseStep],
) -> Result<Vec<StepId>, OperationError> {
    let backward = direction == Direction::Undo;
    let write = |change: &Transaction| {
        let mut next = next_step(change)?;
        steps.iter().map(|step| next.save(operation, &step.step, Some(step.origin), backward)).collect()
    };
    Ok(store.write_to_disk(write)?)
}

/// Marks a step as done.
///
/// `made` is how the new item looks now, or `None` when unknown: undo then asks before removing it.
/// `bin` is where a recycled item lies in the bin. Without it, that step cannot be undone.
pub fn mark_done(store: &Store, step: StepId, made: Option<Stamp>, bin: Option<&Path>) -> Result<(), OperationError> {
    let size = made.map(|made| i64::try_from(made.size).unwrap_or(i64::MAX));
    let modified = made.and_then(|made| made.modified).map(to_nanos);
    Ok(store.write(|change| {
        change.execute(
            "UPDATE steps SET state = 2 WHERE state = 1
             AND (operation, origin) = (SELECT operation, origin FROM steps WHERE id = ?1)",
            [step.0],
        )?;
        change.execute(
            "UPDATE steps SET state = 1, made_folder = ?2, made_size = ?3, made_modified = ?4, bin = ?5 WHERE id = ?1",
            params![step.0, made.map(|made| made.kind == ItemKind::Folder), size, modified, bin.map(to_bytes)],
        )?;
        // Tags and notes go with the item, in the same change to the database.
        let happened = saved_step(change, step)?;
        happened.map_or(Ok(()), |step| follow(change, &step))
    })?)
}

pub(super) fn saved_step(change: &Transaction, step: StepId) -> rusqlite::Result<Option<Step>> {
    let mut read = change.prepare("SELECT kind, source, target FROM steps WHERE id = ?1")?;
    read.query_row([step.0], |row| read_step(row, 0)).optional()
}

/// Forgets steps that failed, were skipped or were cancelled, so undo leaves them alone.
pub fn mark_not_done(store: &Store, steps: &[StepId]) -> Result<(), OperationError> {
    Ok(store.write(|change| {
        let mut forget = change.prepare("DELETE FROM steps WHERE id = ?1 AND state = 0")?;
        steps.iter().try_for_each(|step| forget.execute([step.0]).map(drop))
    })?)
}

/// Steps that were saved but never marked. Call it at the start, before any new operation.
pub fn cut_off(store: &Store) -> Result<Vec<CutOffStep>, OperationError> {
    let mut read = prepare(store, "SELECT id, kind, source, target FROM steps WHERE state = 0 ORDER BY id")?;
    let rows = read.query_map([], |row| Ok(CutOffStep { id: StepId(row.get(0)?), step: read_step(row, 1)? }));
    Ok(rows.and_then(Iterator::collect).map_err(StoreError::from)?)
}

/// Forgets all but the newest `keep` entries. What was cut off and not looked at stays. Returns how many went.
///
/// Files are not touched. What lies in the Recycle Bin stays there.
pub fn shorten(store: &Store, keep: usize) -> Result<usize, OperationError> {
    Ok(store.write(|change| {
        let old = "SELECT id FROM operations WHERE id <= coalesce((SELECT id FROM operations ORDER BY id DESC
                       LIMIT 1 OFFSET ?1), 0)
                   AND NOT EXISTS (SELECT 1 FROM steps WHERE operation = operations.id AND state = 0)";
        let keep = i64::try_from(keep).unwrap_or(i64::MAX);
        change.execute("CREATE TEMP TABLE forgotten (id INTEGER PRIMARY KEY)", [])?;
        change.execute(&format!("INSERT INTO forgotten {old}"), [keep])?;
        change.execute("DELETE FROM steps WHERE operation IN (SELECT id FROM forgotten)", [])?;
        let count = change.execute("DELETE FROM operations WHERE id IN (SELECT id FROM forgotten)", [])?;
        change.execute("DROP TABLE forgotten", [])?;
        Ok(count)
    })?)
}

/// The newest `limit` entries, newest first.
pub fn history(store: &Store, limit: usize) -> Result<Vec<HistoryEntry>, OperationError> {
    // The last test in "can" is the same rule as `undo::reverse`.
    let mut read = prepare(
        store,
        "WITH newest AS (
             SELECT * FROM operations WHERE EXISTS (SELECT 1 FROM steps WHERE operation = operations.id AND state <> 0)
             ORDER BY id DESC LIMIT ?1
         ), looked AS (
             SELECT operation, id, origin, state, backward,
                 state = 1 AND kind NOT IN ('delete', 'copy_over', 'move_over') AND (kind <> 'recycle' OR bin IS NOT NULL) AS can
             FROM steps WHERE operation IN (SELECT id FROM newest)
         )
         SELECT newest.id, newest.kind, started, sum(looked.id = origin AND state <> 0),
             min(state) > 0 AND max(can AND NOT backward), min(state) > 0 AND max(can AND backward),
             (SELECT iif(kind IN ('restore', 'unpack') OR (newest.kind = 'change_archive' AND kind = 'move_over'),
                 target, coalesce(source, target)) FROM steps
              WHERE operation = newest.id AND state <> 0
              -- The new archive first has another name. The old one, which goes to the bin, has the right one.
              ORDER BY newest.kind = 'change_archive' AND kind <> 'recycle', origin, id LIMIT 1),
             max(iif(can AND backward, looked.id, 0))
         FROM newest JOIN looked ON looked.operation = newest.id GROUP BY newest.id ORDER BY newest.id DESC",
    )?;
    let rows = read.query_map([i64::try_from(limit).unwrap_or(i64::MAX)], |row| {
        let name: String = row.get(1)?;
        let kind = KINDS.iter().find(|(_, known)| *known == name).ok_or(rusqlite::Error::InvalidQuery)?.0;
        Ok(HistoryEntry {
            id: OperationId(row.get(0)?),
            kind,
            started: from_nanos(row.get(2)?),
            steps: row.get(3)?,
            can_undo: row.get(4)?,
            can_redo: row.get(5)?,
            example: read_path(row, 6)?,
            undone: row.get(7)?,
        })
    });
    Ok(rows.and_then(Iterator::collect).map_err(StoreError::from)?)
}

/// What the user did in this entry. `None` when it is not in the history any more.
pub fn kind(store: &Store, operation: OperationId) -> Result<Option<OperationKind>, OperationError> {
    let name: Option<String> = store
        .connection()
        .query_row("SELECT kind FROM operations WHERE id = ?1", [operation.0], |row| row.get(0))
        .optional()
        .map_err(StoreError::from)?;
    Ok(name.and_then(|name| KINDS.iter().find(|(_, known)| *known == name)).map(|(kind, _)| *kind))
}

/// What undoing an operation would do, last step first.
pub fn undo_plan(store: &Store, operation: OperationId) -> Result<Plan, OperationError> {
    reverse_plan(store, operation, Direction::Undo)
}

/// What doing an undone operation again would do, first step first.
pub fn redo_plan(store: &Store, operation: OperationId) -> Result<Plan, OperationError> {
    reverse_plan(store, operation, Direction::Redo)
}

fn reverse_plan(store: &Store, operation: OperationId, direction: Direction) -> Result<Plan, OperationError> {
    let planned = store
        .connection()
        .query_row("SELECT 1 FROM steps WHERE operation = ?1 AND state = 0 LIMIT 1", [operation.0], |_| Ok(()))
        .optional()
        .map_err(StoreError::from)?;
    if planned.is_some() {
        return Err(OperationError::NotSettled);
    }
    let mut read = prepare(
        store,
        "SELECT origin, kind, source, target, bin, made_folder, made_size, made_modified FROM steps
         WHERE operation = ?1 AND state = 1 AND backward = ?2 ORDER BY origin",
    )?;
    let rows = read.query_map(params![operation.0, direction == Direction::Redo], |row| {
        let bin = if row.get_ref(4)? == rusqlite::types::ValueRef::Null { None } else { Some(read_path(row, 4)?) };
        let step = reverse(read_step(row, 1)?, bin);
        Ok((StepId(row.get(0)?), step, read_stamp(row, 5)?))
    });
    let mut plan = Plan::default();
    for row in rows.map_err(StoreError::from)? {
        match row.map_err(StoreError::from)? {
            (origin, Some(step), made) => plan.steps.push(ReverseStep { origin, step, made }),
            _ => plan.cannot += 1,
        }
    }
    if direction == Direction::Undo {
        plan.steps.reverse();
    }
    Ok(plan)
}

fn prepare<'a>(store: &'a Store, sql: &str) -> Result<rusqlite::Statement<'a>, StoreError> {
    Ok(store.connection().prepare(sql)?)
}

/// Saves steps with the next free numbers.
struct NextStep<'a> {
    insert: rusqlite::Statement<'a>,
    id: i64,
}

fn next_step<'a>(change: &'a Transaction) -> rusqlite::Result<NextStep<'a>> {
    let id = change.query_row("SELECT coalesce(max(id), 0) + 1 FROM steps", [], |row| row.get(0))?;
    let insert = change.prepare(
        "INSERT INTO steps (id, operation, origin, backward, state, kind, source, target)
         VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, ?7)",
    )?;
    Ok(NextStep { insert, id })
}

impl NextStep<'_> {
    fn save(
        &mut self,
        operation: OperationId,
        step: &Step,
        origin: Option<StepId>,
        backward: bool,
    ) -> rusqlite::Result<StepId> {
        let id = StepId(self.id);
        let (source, target) = (step.source().map(to_bytes), target_bytes(step)?);
        let origin = origin.unwrap_or(id);
        self.insert.execute(params![id.0, operation.0, origin.0, backward, step_name(step), source, target])?;
        self.id += 1;
        Ok(id)
    }
}
