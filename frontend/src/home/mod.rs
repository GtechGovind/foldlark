//! The Home page: what to continue, apps and what was used lately. On the first day it shows the drives instead.
//!
//! It keeps what the engine sent, already turned into texts, so drawing only puts them on screen.

mod choices;
mod draw;
mod menu;
mod message;
mod moment;
mod parts;
#[cfg(test)]
#[path = "../../tests/unit/home.rs"]
mod tests;
pub(crate) mod words;

use std::{
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    time::{Duration, SystemTime},
};

use backend_core::{
    home::{Never, Reason},
    items::{ItemKind, ItemPath},
    logs::{Job, events},
};
use backend_engine::home::{Drive, DriveKind, DriveState, Home, HomeEvent, Page, SuggestedItem};
use gpui::{Context, Entity, Image, SharedString, Task, Window, prelude::*};

use moment::{Device, Group};

use crate::{
    app::{Backend, Run},
    preview::Cover,
    ui::icons,
};

/// The first files and the first folder are large, on top of the page.
const CARD_FILES: usize = 2;
const CARDS: usize = 3;
const APPS: usize = 4;
/// Pixels of an app icon. Twice what is drawn, for sharp screens.
const APP_ICON: u32 = 80;
/// How round a card is.
const CARD_CORNERS: f32 = 14.;
/// A page that is there sooner shows no placeholders, so nothing flashes.
const SLOW: Duration = Duration::from_millis(100);

/// The Home page.
pub struct HomeView {
    run: Run,
    engine: Home,
    files: Vec<Rc<Item>>,
    folders: Vec<Rc<Item>>,
    apps: Vec<Rc<AppCard>>,
    /// By app id. Kept, so a new page shows them at once.
    icons: HashMap<String, Arc<Image>>,
    /// The large ones, each with a look inside.
    cards: Vec<(Rc<Item>, Entity<Cover>)>,
    /// The other files and folders, the last used first.
    recent: Vec<Rc<Item>>,
    /// What the cards and the list were made for.
    parts: Parts,
    /// What one click opens together again.
    groups: Vec<Rc<Group>>,
    /// Connected drives with their newest files.
    devices: Vec<Device>,
    pins: Vec<ItemPath>,
    /// Only read while there is nothing else to show.
    drives: Vec<DriveRow>,
    /// Rules the user made, to take them back.
    hidden: Rc<[(Never, SharedString)]>,
    /// All answers came in once, so an empty page is really empty.
    is_complete: bool,
    /// Nothing is there yet, and it takes a while.
    is_slow: bool,
    /// The saved pins and choices could not be read.
    is_unreadable: bool,
    message: Option<Message>,
    /// The log line that ends when the page has something to show.
    opening: Option<Job>,
    // Dropping a task cancels its work, so an old answer can never arrive after a new question.
    page_task: Task<()>,
    icons_task: Task<()>,
    drives_task: Task<()>,
    _slow: Task<()>,
    _pins_task: Task<()>,
}

/// The parts of the page that the user wants.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Parts {
    cards: bool,
    apps: bool,
    recent: bool,
    together: bool,
    devices: bool,
    /// Lines in the list.
    most: usize,
}

/// A suggested file or folder, ready to draw.
struct Item {
    path: ItemPath,
    kind: ItemKind,
    name: SharedString,
    place: SharedString,
    reason: SharedString,
    detail: &'static str,
    /// Below a card, such as "Photos, 18 min ago".
    line: SharedString,
    /// In the list: where it is, or why it is here when that says more.
    about: SharedString,
    /// Such as "16:24" or "Yesterday".
    when: SharedString,
    used: Option<SystemTime>,
}

struct AppCard {
    id: String,
    name: SharedString,
    /// The big first letter, until the icon is there.
    letter: SharedString,
    reason: SharedString,
    detail: &'static str,
}

struct DriveRow {
    drive: Drive,
    name: SharedString,
    space: SharedString,
    is_usb: bool,
    /// From 0 to 1, when known.
    used: Option<f32>,
}

/// The line at the bottom, after a choice or a question.
struct Message {
    text: SharedString,
    /// The rule that Undo takes back.
    undo: Option<Never>,
}

impl HomeView {
    pub fn new(run: Run, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let engine = Backend::engine(cx).home;
        let pins = engine.watch_pins();
        let pins_task = cx.spawn(async move |this, cx| {
            while let Ok(pins) = pins.recv().await {
                if this.update(cx, |this, cx| this.show_pins(pins, cx)).is_err() {
                    break;
                }
            }
        });
        let slow = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLOW).await;
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| {
                this.is_slow = this.opening.is_some();
                cx.notify();
            });
        });
        let mut this = Self {
            run,
            parts: Parts::wanted(cx),
            engine,
            files: Vec::new(),
            folders: Vec::new(),
            apps: Vec::new(),
            icons: HashMap::new(),
            cards: Vec::new(),
            recent: Vec::new(),
            groups: Vec::new(),
            devices: Vec::new(),
            pins: Vec::new(),
            drives: Vec::new(),
            hidden: Rc::default(),
            is_complete: false,
            is_slow: false,
            is_unreadable: false,
            message: None,
            opening: None,
            page_task: Task::ready(()),
            icons_task: Task::ready(()),
            drives_task: Task::ready(()),
            _slow: slow,
            _pins_task: pins_task,
        };
        this.refresh(cx);
        this
    }

    /// Reads the suggestions again, such as when Home is shown or a pin changed.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.opening = Some(Job::start(events::HOME_OPEN));
        self.look_at_devices(cx);
        self.load_page(cx);
    }

    /// What is on screen stays until the new page is there, so nothing blinks.
    fn load_page(&mut self, cx: &mut Context<Self>) {
        let Ok(running) = self.engine.page() else {
            self.end_opening(Err("no_thread"));
            return self.say("home.error.start", cx);
        };
        self.page_task = cx.spawn(async move |this, cx| {
            while let Some(event) = running.next().await {
                if this.update(cx, |this, cx| this.show_page(event, cx)).is_err() {
                    break;
                }
            }
        });
    }

    fn show_page(&mut self, event: HomeEvent, cx: &mut Context<Self>) {
        let page = match event {
            HomeEvent::Page(page) => page,
            HomeEvent::Failed(code) => {
                self.end_opening(Err(code));
                self.is_unreadable = true;
                // Without the rules we cannot know what the user hid.
                self.show_suggestions(Page::default(), cx);
                self.is_complete = false;
                return cx.notify();
            }
        };
        self.is_unreadable = false;
        self.show_suggestions(page, cx);
        self.load_icons(cx);
        if self.is_first_day() {
            self.load_drives(cx);
        } else {
            (self.drives, self.drives_task) = (Vec::new(), Task::ready(()));
        }
        self.read_rules();
        self.end_opening(Ok(self.files.len() + self.folders.len() + self.apps.len()));
        cx.notify();
    }

    fn show_suggestions(&mut self, page: Page, cx: &mut Context<Self>) {
        let (now, offset) = (SystemTime::now(), Backend::engine(cx).files.clock_offset());
        let items = |list: Vec<SuggestedItem>, kind| {
            list.into_iter().map(|item| Rc::new(Item::new(item, kind, now, offset))).collect()
        };
        self.files = items(page.files, ItemKind::File);
        self.folders = items(page.folders, ItemKind::Folder);
        self.groups = page.together.into_iter().map(|group| Rc::new(Group::new(group, now, offset))).collect();
        let app = |app: backend_engine::home::SuggestedApp| {
            Rc::new(AppCard {
                letter: app
                    .name
                    .chars()
                    .next()
                    .map(|letter| letter.to_uppercase().to_string())
                    .unwrap_or_default()
                    .into(),
                name: app.name.into(),
                id: app.id,
                reason: words::reason(&app.reason, true),
                detail: words::detail(&app.reason, true),
            })
        };
        self.apps = page.apps.into_iter().take(APPS).map(app).collect();
        // Once sure, the hint of the first day stays while the page is ranked again.
        self.is_complete |= page.is_complete;
        self.arrange(cx);
    }

    /// Nothing was used yet, and that is sure.
    fn is_first_day(&self) -> bool {
        self.is_complete && !self.is_unreadable && self.files.is_empty() && self.folders.is_empty()
    }

    /// Deals the files and folders out to the cards and the list. What is switched off leaves its place to the other.
    fn arrange(&mut self, cx: &mut Context<Self>) {
        self.parts = Parts::wanted(cx);
        let mut chosen: Vec<Rc<Item>> = Vec::new();
        if self.parts.cards {
            chosen.extend(self.files.iter().take(CARD_FILES).cloned());
            chosen.extend(self.folders.iter().take(CARDS - chosen.len()).cloned());
            chosen.extend(self.files.iter().skip(CARD_FILES).take(CARDS - chosen.len()).cloned());
        }
        let mut old = std::mem::take(&mut self.cards);
        let is_chosen = |item: &&Rc<Item>| !chosen.iter().any(|card| Rc::ptr_eq(card, item));
        self.recent = match self.parts.recent {
            true => self.files.iter().chain(&self.folders).filter(is_chosen).cloned().collect(),
            false => Vec::new(),
        };
        // Those without a time come last, in the order of the engine.
        self.recent.sort_by_key(|item| std::cmp::Reverse(item.used));
        self.recent.truncate(self.parts.most);
        self.cards = chosen
            .into_iter()
            .map(|item| {
                // The same item keeps its picture, so nothing blinks.
                let kept = old.iter().position(|(card, _)| card.path == item.path).map(|at| old.swap_remove(at).1);
                let cover = kept.unwrap_or_else(|| cx.new(|cx| Cover::new(CARD_CORNERS, cx)));
                cover.update(cx, |cover, cx| cover.show(&item.path, item.kind, item.used, cx));
                (item, cover)
            })
            .collect();
    }

    fn load_icons(&mut self, cx: &mut Context<Self>) {
        let ids = self.apps.iter().map(|app| app.id.clone()).filter(|id| !self.icons.contains_key(id)).collect();
        // Without a thread the letters stay.
        let Ok(running) = Backend::engine(cx).search.app_icons(ids, APP_ICON) else { return };
        self.icons_task = cx.spawn(async move |this, cx| {
            while let Some((id, icon)) = running.next().await {
                let Some(icon) = icon else { continue };
                let shown = this.update(cx, |this, cx| {
                    this.icons.insert(id, icons::app(icon));
                    cx.notify();
                });
                if shown.is_err() {
                    break;
                }
            }
        });
    }

    fn load_drives(&mut self, cx: &mut Context<Self>) {
        // The same problem as in `load_page`, which tells the user.
        let Ok(running) = self.engine.drives() else { return };
        self.drives_task = cx.spawn(async move |this, cx| {
            let mut found = Vec::new();
            while let Some(drive) = running.next().await {
                found.push(drive.root.clone());
                if this.update(cx, |this, cx| this.show_drive(drive, cx)).is_err() {
                    return;
                }
            }
            // The window may be closing. Then there is nothing left to do.
            let _ = this.update(cx, |this, cx| {
                this.drives.retain(|row| found.contains(&row.drive.root));
                cx.notify();
            });
        });
    }

    fn show_drive(&mut self, drive: Drive, cx: &mut Context<Self>) {
        let place = self.drives.binary_search_by(|row| row.drive.root.cmp(&drive.root));
        // While it is asked again, the last answer is better than "Checking…".
        if let Ok(place) = place
            && drive.state == DriveState::Waiting
            && self.drives[place].drive.state != DriveState::Waiting
        {
            return;
        }
        let (name, space) = words::drive(&drive);
        let used = match &drive.state {
            DriveState::Ready(volume) if volume.space.total > 0 => {
                Some(1.0 - (volume.space.free as f64 / volume.space.total as f64).min(1.0) as f32)
            }
            _ => None,
        };
        let is_usb = drive.kind == DriveKind::Removable;
        let row = DriveRow { drive, name, space, is_usb, used };
        match place {
            Ok(place) => self.drives[place] = row,
            Err(place) => self.drives.insert(place, row),
        }
        cx.notify();
    }

    fn end_opening(&mut self, result: Result<usize, &'static str>) {
        match (self.opening.take(), result) {
            (Some(job), Ok(count)) => job.done(Some(count as u64)),
            (Some(job), Err(code)) => job.failed(code),
            (None, _) => {}
        }
    }
}

impl Parts {
    fn wanted(cx: &gpui::App) -> Self {
        Backend::engine(cx).settings.read(|now| Self {
            cards: now.home_continue,
            apps: now.home_apps,
            recent: now.home_recent,
            together: now.home_together,
            devices: now.home_devices,
            most: usize::from(now.recent_files.clamp(4, 20)),
        })
    }
}

impl Item {
    fn new(item: SuggestedItem, kind: ItemKind, now: SystemTime, offset: i64) -> Self {
        // A folder is often here for the files in it. Then its own last use would tell another story.
        let used = item.used.filter(|_| !matches!(item.reason, Reason::FilesUsedInside(_)));
        let reason = words::reason(&item.reason, false);
        // The time says already when it was used.
        let is_plain = used.is_some() && matches!(item.reason, Reason::Edited(_) | Reason::Opened(_));
        let folder = item.path.parent().map(words::name).unwrap_or_default();
        Self {
            line: words::line(&folder, &reason, used, now, offset),
            about: if is_plain { folder } else { reason.clone() },
            when: words::when(used, now, offset),
            used,
            name: words::name(&item.path),
            place: words::place(&item.path),
            reason,
            detail: words::detail(&item.reason, false),
            path: item.path,
            kind,
        }
    }
}
