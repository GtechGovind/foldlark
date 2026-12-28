//! What other programs add below our rows, what a cloud service adds beside a row of ours, and the places of "Send to".
//! All arrive while the menu is open.

use std::{rc::Rc, sync::Arc, time::Duration};

use backend_core::{
    items::ItemPath,
    navigation::{Place, is_remote},
};
use backend_engine::{
    Running,
    menus::{AddOn, Entry, Image, Place as SendPlace, Target},
};
use gpui::{App, Context, FutureExt, RenderImage, Task};

use super::{
    Request, edit,
    edit::id_of_other,
    layer::MenuLayer,
    open::Open,
    rows::{Choice, Menu, Row},
};
use crate::{app::Backend, preview::to_image};

/// Other programs get a word on the screen only when they take longer.
const PATIENCE: Duration = Duration::from_millis(300);
/// Rows that may come, as long as nobody knows better.
const FIRST_GUESS: usize = 3;
/// Naming more files would take Windows longer than anybody waits for a menu.
const MOST_ITEMS: usize = 1000;
/// Our row that opens the places.
const SEND_TO: &str = "menus.send_to";
/// Our row that opens what the cloud service of these files adds, such as a share link and older versions.
const CLOUD: &str = "menus.cloud_service";
/// Rows of other programs have names of their own.
const OTHER: &str = "menus.other";
const WAITING: &str = "menus.others.looking";

/// What to ask other programs about. `None` for places that are not on a disk, such as an open archive or a server.
pub fn target(request: &Request) -> Option<Target> {
    if request.now.in_archive {
        return None;
    }
    let folder = match (&request.place, &request.items[..]) {
        (Place::Folder(folder), []) => folder.clone(),
        // Search results are in other folders than the open one. A drive is in none.
        (Place::Folder(_) | Place::Home, [first, ..]) => first.parent().unwrap_or(first).to_path_buf(),
        _ => return None,
    };
    if is_remote(&folder) {
        return None;
    }
    (request.items.len() <= MOST_ITEMS).then(|| Target { folder, items: request.items.clone(), is_drop: false })
}

/// Our row for "Send to", before its places are known.
pub fn send_to() -> Row {
    Row::sub("forward", SEND_TO, note("menus.send_to.looking"))
}

/// Our row for the entries of the cloud service, before they are known.
pub fn cloud_service() -> Row {
    Row::sub("share", CLOUD, note(WAITING))
}

/// Takes out our rows that nobody would fill: for more files than others are asked about, or when the user wants no
/// entries of other programs.
pub fn leave_out(menu: &mut Menu, can_ask: bool, has_others: bool) {
    let stays = |row: &Row| match row.label {
        SEND_TO => can_ask,
        CLOUD => has_others,
        _ => true,
    };
    menu.groups.iter_mut().for_each(|group| group.retain(stays));
    menu.groups.retain(|group| !group.is_empty());
}

/// Whether the user wants entries of other programs.
pub fn is_on(cx: &App) -> bool {
    Backend::engine(cx).settings.read(|settings| settings.other_menus)
}

fn note(label: &'static str) -> Menu {
    Menu::new(vec![vec![Row::note(label)]])
}

impl MenuLayer {
    /// How many rows of other programs to expect.
    pub(super) fn room_for_others(&self, cx: &Context<Self>) -> usize {
        if is_on(cx) { self.usual_others.unwrap_or(FIRST_GUESS) } else { 0 }
    }

    /// Fills the open menu with what other programs say about `target`.
    pub(super) fn ask_others(&mut self, target: Target, cx: &mut Context<Self>) {
        let menus = Backend::engine(cx).menus;
        self.others.clear();
        // Without a thread the menu stays as it is.
        if !target.items.is_empty()
            && !target.is_drop
            && let Ok(places) = menus.send_places()
        {
            self.others.push(Self::add_places(places, target.items.clone().into(), cx));
        }
        if let Ok(entries) = menus.entries(target.clone()) {
            self.others.push(Self::add_entries(entries, target.into(), cx));
        }
    }

    fn add_places(places: Running<Vec<SendPlace>>, files: Rc<[ItemPath]>, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |layer, cx| {
            let places = places.next().await.unwrap_or_default();
            // The window may be closed by now.
            let _ = layer.update(cx, |layer, cx| layer.set_beside(SEND_TO, places_menu(places, &files), cx));
        })
    }

    fn set_beside(&mut self, label: &str, menu: Menu, cx: &mut Context<Self>) {
        self.plain.menu.set_beside(|row| row.label == label, menu.clone());
        self.fill(cx, |open| open.menu.set_beside(|row| row.label == label, menu));
    }

    pub(super) fn add_entries(
        entries: Running<(AddOn, Vec<Entry>)>,
        target: Rc<Target>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn(async move |layer, cx| {
            let (mut count, mut is_late) = (0, false);
            let mut cloud = Vec::new();
            loop {
                let next = if is_late {
                    Ok(entries.next().await)
                } else {
                    entries.next().with_timeout(PATIENCE, cx.background_executor()).await
                };
                is_late |= next.is_err();
                let is_end = matches!(next, Ok(None));
                let filled = layer.update(cx, |layer, cx| {
                    let has_place = layer.plain.menu.all().any(|row| row.label == CLOUD);
                    let rows = match next.ok().flatten() {
                        Some((add_on, entries)) if add_on.is_cloud && has_place => {
                            cloud.extend(groups(&target, entries));
                            layer.set_beside(CLOUD, Menu::new(cloud.clone()), cx);
                            Vec::new()
                        }
                        Some((add_on, entries)) => rows(&target, &add_on.id, entries),
                        None => Vec::new(),
                    };
                    if is_end && cloud.is_empty() {
                        layer.set_beside(CLOUD, note("menus.cloud_service.none"), cx);
                    }
                    count += layer.arrive(rows, is_late && !is_end, target.is_drop, cx);
                    if is_end && !target.is_drop {
                        layer.usual_others = Some(count);
                        layer.note_missed();
                    }
                });
                if is_end || filled.is_err() {
                    return;
                }
            }
        })
    }

    /// Puts new rows in the open menu, and returns how many came below ours.
    fn arrive(&mut self, rows: Vec<Row>, is_waiting: bool, is_drop: bool, cx: &mut Context<Self>) -> usize {
        for row in &rows {
            self.missed.remove(row.id());
        }
        if !is_drop {
            add(&mut self.plain.menu, rows.clone(), false);
        }
        let mut count = 0;
        self.fill(cx, |open| {
            let rest = edit::arrive(&mut open.menu, rows, &open.edit);
            count = rest.len();
            add(&mut open.menu, rest, is_waiting);
        });
        count
    }

    /// All have answered, and these entries were not among them.
    fn note_missed(&mut self) {
        let waiting = self.open.iter().flat_map(|open| open.menu.all()).filter(|row| edit::is_waiting(row));
        self.missed.extend(waiting.filter_map(|row| row.id.clone()));
    }

    fn fill(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Open)) {
        if let Some(open) = &mut self.open {
            change(open);
            cx.notify();
        }
    }
}

/// Puts `rows` below everything else, so that nothing moves. `is_waiting` says that more may come.
fn add(menu: &mut Menu, rows: Vec<Row>, is_waiting: bool) {
    let is_theirs = |row: &Row| row.label == WAITING || row.label == OTHER;
    let mut group = menu.groups.pop_if(|group| group.iter().any(is_theirs)).unwrap_or_default();
    group.retain(|row| row.label != WAITING);
    group.extend(rows);
    if is_waiting {
        group.push(Row::note(WAITING));
    }
    if !group.is_empty() {
        menu.groups.push(group);
    }
}

/// `add_on` is the id of the program that gave them.
fn rows(target: &Rc<Target>, add_on: &str, entries: Vec<Entry>) -> Vec<Row> {
    let row = |mut entry: Entry| {
        let below = std::mem::take(&mut entry.below);
        let id = Some(id_of_other(add_on, &entry.label).into());
        let sub = (!below.is_empty()).then(|| Menu::new(groups(target, below)));
        Row { id, sub, ..one(target, entry) }
    };
    entries.into_iter().map(row).collect()
}

/// The rows of a list. Only one menu fits beside another, so a list inside it becomes a part with its name on top.
fn groups(target: &Rc<Target>, entries: Vec<Entry>) -> Vec<Vec<Row>> {
    let mut all = vec![Vec::new()];
    for mut entry in entries {
        if entry.starts_group {
            all.push(Vec::new());
        }
        let below = std::mem::take(&mut entry.below);
        if below.is_empty() {
            if let Some(group) = all.last_mut() {
                group.push(one(target, entry));
            }
            continue;
        }
        let title = Row { name: Some(entry.label.into()), ..Row::note(OTHER) };
        let mut inside = groups(target, below);
        inside[0].insert(0, title);
        all.extend(inside);
        all.push(Vec::new());
    }
    all
}

fn one(target: &Rc<Target>, entry: Entry) -> Row {
    Row {
        icon: None,
        picture: entry.icon.and_then(picture),
        name: Some(entry.label.into()),
        blocked: entry.is_blocked.then_some(""),
        checked: entry.is_checked.then_some(true),
        ..Row::new("", OTHER, Choice::Other(target.clone(), entry.choice))
    }
}

fn places_menu(places: Vec<SendPlace>, files: &Rc<[ItemPath]>) -> Menu {
    if places.is_empty() {
        return note("menus.send_to.none");
    }
    let row = |place: SendPlace| Row {
        icon: None,
        picture: place.icon.and_then(picture),
        name: Some(place.name.into()),
        ..Row::new("", SEND_TO, Choice::SendTo(files.clone(), place.path))
    };
    Menu::new(vec![places.into_iter().map(row).collect()])
}

fn picture(image: Image) -> Option<Arc<RenderImage>> {
    to_image(image.into())
}

#[cfg(test)]
#[path = "../../tests/unit/menus/others.rs"]
mod tests;
