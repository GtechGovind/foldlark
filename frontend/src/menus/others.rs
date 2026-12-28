//! What other programs add to "Other apps", what a cloud service adds to a row of "More", and the places of "Send to".
//! All arrive while the menu is open.

use std::rc::Rc;

use backend_core::{
    items::ItemPath,
    navigation::{Place, is_remote},
};
use backend_engine::{
    Running,
    menus::{AddOn, Entry, Place as SendPlace, Target},
};
use gpui::{App, Context, Rgba, Task};

use super::{
    Request,
    edit::id_of_other,
    layer::MenuLayer,
    levels::{Levels, OTHERS, WAITING},
    picture::picture,
    rows::{Choice, Menu, Row},
    scripts::SCRIPTS,
};
use crate::{
    app::{Backend, Command, FileWork},
    ui::theme::colors,
};

/// Naming more files would take Windows longer than anybody waits for a menu.
const MOST_ITEMS: usize = 1000;
/// Our row that opens the places.
const SEND_TO: &str = "menus.send_to";
/// Our row that opens what the cloud service of these files adds, such as a share link and older versions.
pub const CLOUD: &str = "menus.cloud_service";
/// Rows of other programs have names of their own.
pub const OTHER: &str = "menus.other";

/// What to ask other programs about. `None` for places that are not on a disk, such as an open archive or a server.
pub fn target(request: &Request) -> Option<Target> {
    if request.now.in_archive {
        return None;
    }
    let folder = match (&request.place, &request.items[..]) {
        (Place::Folder(folder), []) => folder.clone(),
        // Search results are in other folders than the open one. A drive is in none.
        (Place::Folder(_) | Place::List(_) | Place::Home, [first, ..]) => first.parent().unwrap_or(first).to_path_buf(),
        _ => return None,
    };
    if is_remote(&folder) {
        return None;
    }
    (request.items.len() <= MOST_ITEMS).then(|| Target { folder, items: request.items.to_vec(), is_drop: false })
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
pub fn leave_out(levels: &mut Levels, can_ask: bool, has_others: bool) {
    let stays = |row: &Row| match row.label {
        SEND_TO => can_ask,
        CLOUD => has_others,
        _ => true,
    };
    levels.first.groups.iter_mut().chain(&mut levels.more).for_each(|group| group.retain(stays));
    levels.first.groups.retain(|group| !group.is_empty());
}

/// Whether the user wants entries of other programs.
pub fn is_on(cx: &App) -> bool {
    Backend::engine(cx).settings.read(|settings| settings.other_menus)
}

fn note(label: &'static str) -> Menu {
    Menu::new(vec![vec![Row::note(label)]])
}

impl MenuLayer {
    /// Asks for the places of "Send to", and other programs for what they add.
    pub(super) fn ask_others(&mut self, cx: &mut Context<Self>) {
        self.others.clear();
        let Some(target) = self.plain.target.clone() else { return };
        let menus = Backend::engine(cx).menus;
        // Without a thread the menu stays as it is.
        if !target.items.is_empty()
            && !target.is_drop
            && let Ok(places) = menus.send_places()
        {
            // Both at the same time. Without a thread there is no burner in the list.
            let burner = Backend::engine(cx).drives.can_burn().ok();
            self.others.push(Self::add_places(places, burner, target.items.clone().into(), cx));
        }
        if self.plain.levels.others.is_some() {
            match menus.entries(target.clone()) {
                Ok(entries) => self.others.push(Self::add_entries(entries, target.into(), cx)),
                Err(_) => self.plain.is_waiting = false,
            }
        }
    }

    fn add_places(
        places: Running<Vec<SendPlace>>,
        burner: Option<Running<bool>>,
        files: Rc<[ItemPath]>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let text = colors(cx).text;
        cx.spawn(async move |layer, cx| {
            let show = |menu: Menu, cx: &mut gpui::AsyncApp| {
                // The window may be closed by now.
                let _ = layer.update(cx, |layer, cx| {
                    layer.plain.levels.first.set_beside(|row| row.label == SEND_TO, menu);
                    layer.refresh(cx);
                });
            };
            let menu = places_menu(places.next().await.unwrap_or_default(), &files, text);
            show(menu.clone(), cx);
            let Some(burner) = burner else { return };
            if burner.next().await == Some(true) {
                show(with_burner(menu, &files), cx);
            }
        })
    }

    pub(super) fn add_entries(
        entries: Running<(AddOn, Vec<Entry>)>,
        target: Rc<Target>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let text = colors(cx).text;
        cx.spawn(async move |layer, cx| {
            let mut cloud = Vec::new();
            while let Some((add_on, entries)) = entries.next().await {
                let shown = layer.update(cx, |layer, cx| {
                    if add_on.is_cloud && layer.plain.levels.all().any(|row| row.label == CLOUD) {
                        cloud.extend(groups(&target, entries, text));
                        layer.fill_cloud(Menu::new(cloud.clone()), cx);
                    } else {
                        layer.arrive(rows(&target, &add_on.id, entries, text), cx);
                    }
                });
                // The window may be closed by now.
                if shown.is_err() {
                    return;
                }
            }
            let _ = layer.update(cx, |layer, cx| {
                if cloud.is_empty() {
                    layer.fill_cloud(note("menus.cloud_service.none"), cx);
                }
                layer.all_came(target.is_drop, cx);
            });
        })
    }

    fn fill_cloud(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.plain.levels.all_mut().filter(|row| row.label == CLOUD).for_each(|row| row.sub = Some(menu.clone()));
        self.refresh(cx);
    }

    fn arrive(&mut self, rows: Vec<Row>, cx: &mut Context<Self>) {
        for row in &rows {
            self.missed.remove(row.id());
        }
        self.plain.levels.others.get_or_insert_default().extend(rows);
        self.refresh(cx);
    }

    fn all_came(&mut self, is_drop: bool, cx: &mut Context<Self>) {
        self.plain.is_waiting = false;
        self.refresh(cx);
        let Some(open) = self.open.as_ref().filter(|_| !is_drop) else { return };
        let theirs = open.menu.all().find(|row| row.label == OTHERS).and_then(|row| row.sub.as_ref());
        self.usual_others = theirs.map(|menu| menu.all().count());
        let came = |id: &String| self.plain.levels.others.iter().flatten().any(|row| row.id() == id);
        let awaited = open.live.iter().flat_map(|live| &live.awaited);
        let missed = awaited.filter(|id| *id != SCRIPTS && !came(id)).cloned().collect::<Vec<_>>();
        self.missed.extend(missed);
    }
}

/// `add_on` is the id of the program that gave them. `text` is the colour of the text beside their icons.
fn rows(target: &Rc<Target>, add_on: &str, entries: Vec<Entry>, text: Rgba) -> Vec<Row> {
    let row = |entry: Entry| Row { id: Some(id_of_other(add_on, &entry.label).into()), ..one(target, entry, text) };
    entries.into_iter().map(row).collect()
}

/// The rows of a list, with a line where the program wants one.
fn groups(target: &Rc<Target>, entries: Vec<Entry>, text: Rgba) -> Vec<Vec<Row>> {
    let mut all = Vec::new();
    for entry in entries {
        if entry.starts_group || all.is_empty() {
            all.push(Vec::new());
        }
        if let Some(group) = all.last_mut() {
            group.push(one(target, entry, text));
        }
    }
    all
}

fn one(target: &Rc<Target>, entry: Entry, text: Rgba) -> Row {
    Row {
        icon: None,
        picture: entry.icon.and_then(|icon| picture(icon, text)),
        sub: (!entry.below.is_empty()).then(|| Menu::new(groups(target, entry.below, text))),
        name: Some(entry.label.into()),
        blocked: entry.is_blocked.then_some(""),
        checked: entry.is_checked.then_some(true),
        ..Row::new("", OTHER, Choice::Other(target.clone(), entry.choice))
    }
}

fn places_menu(places: Vec<SendPlace>, files: &Rc<[ItemPath]>, text: Rgba) -> Menu {
    if places.is_empty() {
        return note("menus.send_to.none");
    }
    let row = |place: SendPlace| Row {
        icon: None,
        picture: place.icon.and_then(|icon| picture(icon, text)),
        name: Some(place.name.into()),
        ..Row::new("", SEND_TO, Choice::SendTo(files.clone(), place.path))
    };
    Menu::new(vec![places.into_iter().map(row).collect()])
}

/// Puts the disc burner below the places, so that none of them moves.
fn with_burner(mut menu: Menu, files: &Rc<[ItemPath]>) -> Menu {
    // "Nowhere to send to" is not true any more.
    menu.groups.retain(|group| group.iter().any(|row| !matches!(row.choice, Choice::Nothing)));
    menu.groups.push(vec![Row::ask("disc", "menus.burn", Command::Work(FileWork::Burn(files.to_vec())))]);
    menu
}

#[cfg(test)]
#[path = "../../tests/unit/menus/others.rs"]
mod tests;
