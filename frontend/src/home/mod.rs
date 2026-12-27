//! The Home page: files to continue, apps, pins, recent folders and drives.
//!
//! It keeps what the engine sent, already turned into texts, so drawing only puts them on screen.

mod choices;
mod draw;
mod menu;
mod message;
mod pins;
#[cfg(test)]
mod tests;
mod words;

use std::{collections::HashMap, rc::Rc, sync::Arc, time::SystemTime};

use backend_core::{
    home::{Never, Reason},
    items::{ItemKind, ItemPath},
    logs::{Job, events},
};
use backend_engine::home::{Drive, DriveState, Home, HomeEvent, Page, Pin, SuggestedItem};
use gpui::{Context, Image, SharedString, Task, Window};

use crate::{
    app::{Backend, Run},
    ui::icons,
};

/// As many as the design has room for. The engine sends more, to fill gaps after hiding one.
const MOST_FILES: usize = 7;
const MOST_FOLDERS: usize = 6;
const MOST_APPS: usize = 6;
/// Pixels of an app icon. Twice what is drawn, for sharp screens.
const APP_ICON: u32 = 68;

/// The Home page.
pub struct HomeView {
    run: Run,
    engine: Home,
    files: Vec<Rc<Item>>,
    folders: Vec<Rc<Item>>,
    apps: Vec<Rc<AppCard>>,
    /// By app id. Kept, so a new page shows them at once.
    icons: HashMap<String, Arc<Image>>,
    pins: Vec<Rc<Pin>>,
    drives: Vec<DriveRow>,
    /// Rules the user made, for "Why these files?".
    hidden: Rc<[(Never, SharedString)]>,
    /// All answers came in once, so an empty page is really empty.
    is_complete: bool,
    /// The saved pins and choices could not be read.
    is_unreadable: bool,
    message: Option<Message>,
    /// The log line that ends when the page has something to show.
    opening: Option<Job>,
    // Dropping a task cancels its work, so an old answer can never arrive after a new question.
    page_task: Task<()>,
    icons_task: Task<()>,
    drives_task: Task<()>,
    _pins_task: Task<()>,
}

/// A suggested file or folder, ready to draw.
struct Item {
    path: ItemPath,
    kind: ItemKind,
    name: SharedString,
    place: SharedString,
    reason: SharedString,
    detail: &'static str,
    age: SharedString,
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
        let mut this = Self {
            run,
            engine,
            files: Vec::new(),
            folders: Vec::new(),
            apps: Vec::new(),
            icons: HashMap::new(),
            pins: Vec::new(),
            drives: Vec::new(),
            hidden: Rc::default(),
            is_complete: false,
            is_unreadable: false,
            message: None,
            opening: None,
            page_task: Task::ready(()),
            icons_task: Task::ready(()),
            drives_task: Task::ready(()),
            _pins_task: pins_task,
        };
        this.refresh(cx);
        this
    }

    /// Reads the suggestions again, such as when Home is shown or a pin changed.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.opening = Some(Job::start(events::HOME_OPEN));
        self.load_page(cx);
        self.load_drives(cx);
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
                self.show_suggestions(Page::default());
                self.is_complete = false;
                return cx.notify();
            }
        };
        self.is_unreadable = false;
        self.show_suggestions(page);
        self.load_icons(cx);
        self.read_rules();
        self.end_opening(Ok(self.files.len() + self.folders.len() + self.apps.len()));
        cx.notify();
    }

    fn show_suggestions(&mut self, page: Page) {
        let now = SystemTime::now();
        let items = |list: Vec<SuggestedItem>, kind, most| {
            list.into_iter().take(most).map(|item| Rc::new(Item::new(item, kind, now))).collect()
        };
        self.files = items(page.files, ItemKind::File, MOST_FILES);
        self.folders = items(page.folders, ItemKind::Folder, MOST_FOLDERS);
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
        self.apps = page.apps.into_iter().take(MOST_APPS).map(app).collect();
        // Once sure, the hint of the first day stays while the page is ranked again.
        self.is_complete |= page.is_complete;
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
        let row = DriveRow { drive, name, space, used };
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

impl Item {
    fn new(item: SuggestedItem, kind: ItemKind, now: SystemTime) -> Self {
        // A folder is often here for the files in it. Then its own last use would tell another story.
        let used = item.used.filter(|_| !matches!(item.reason, Reason::FilesUsedInside(_)));
        Self {
            name: words::name(&item.path),
            place: words::place(&item.path),
            reason: words::reason(&item.reason, false),
            detail: words::detail(&item.reason, false),
            age: words::age(used, now, &item.reason),
            path: item.path,
            kind,
        }
    }
}
