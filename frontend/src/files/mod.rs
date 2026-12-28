//! Shows one folder: rows or icons, selecting, dragging and renaming in place.
//!
//! The engine sends finished rows, and the view keeps the last ones. What the user does is
//! spread over `input`, and `draw` puts it on screen.

mod choose;
mod cloud;
mod cut;
mod draw;
mod facts;
mod far;
mod filter;
mod gallery;
mod git;
mod input;
mod lines;
mod nested;
mod parents;
mod pick;
mod rows;
mod scroll;
mod settings;
mod sizes;
#[cfg(test)]
#[path = "../../tests/unit/files.rs"]
mod tests;
#[cfg(test)]
#[path = "../../tests/unit/files/archives.rs"]
mod tests_archives;
#[cfg(test)]
#[path = "../../tests/unit/files/change.rs"]
mod tests_change;
#[cfg(test)]
#[path = "../../tests/unit/files/gallery.rs"]
mod tests_gallery;
#[cfg(test)]
#[path = "../../tests/unit/files/git.rs"]
mod tests_git;
#[cfg(test)]
#[path = "../../tests/unit/files/groups.rs"]
mod tests_groups;
#[cfg(test)]
#[path = "../../tests/unit/files/loading.rs"]
mod tests_loading;
#[cfg(test)]
#[path = "../../tests/unit/files/names.rs"]
mod tests_names;
#[cfg(test)]
#[path = "../../tests/unit/files/nested.rs"]
mod tests_nested;
#[cfg(test)]
#[path = "../../tests/unit/files/parents.rs"]
mod tests_parents;
#[cfg(test)]
#[path = "../../tests/unit/files/select.rs"]
mod tests_select;
#[cfg(test)]
#[path = "../../tests/unit/files/settings.rs"]
mod tests_settings;
#[cfg(test)]
#[path = "../../tests/unit/files/show.rs"]
mod tests_show;
#[cfg(test)]
#[path = "../../tests/unit/files/views.rs"]
mod tests_views;
#[cfg(test)]
#[path = "../../tests/unit/files/work.rs"]
mod tests_work;
mod views;
pub mod words;

pub use choose::choose_columns;
pub use cut::set_cut;
pub use draw::columns::ShownColumn;
pub use draw::icons::{file_icon, kind_icon};
pub use facts::{FolderFacts, ShownAs};
pub use input::drag::{drag_files, dropped_on_disk, packed_files_ready};
pub use input::inner_drag::InnerDrag;

pub use git::Branch;
use std::path::Path;

use std::hash::{DefaultHasher, Hash, Hasher};

use backend_core::{
    items::{ItemKind, ItemPath, Jump, SavedSelection, Selection},
    navigation::{Place, Visit, is_remote},
    settings::{ColumnView, Settings, ViewAs},
};
use backend_engine::{
    archives::is_archive,
    files::{Look, OpenFolder, Rows},
};
use gpui::{
    AnyWindowHandle, App, Context, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement, Render,
    Styled, Subscription, Task, UniformListScrollHandle, Window, div, px, relative,
};

use crate::{
    app::{Backend, Command, Run},
    files::{
        cloud::Clouds, draw::added::AddedColumns, draw::pictures::Pictures, draw::properties::Details,
        draw::states::State, draw::sums::Sums, filter::FilterBar, git::Git, input::mouse::Pointer,
        input::rename::Renaming, parents::Parents, pick::PickBar, settings::Chosen, sizes::TEXT_LINE, views::Origin,
    },
    ui::theme::sizes,
};

/// One pane that shows a folder or the Recycle Bin.
pub struct FolderView {
    place: Place,
    run: Run,
    focus: FocusHandle,
    window: AnyWindowHandle,

    folder: Option<OpenFolder>,
    /// Reads the folder's events. Dropping it cancels the work.
    reader: Task<()>,
    state: State,
    /// Counts the seconds while the folder is being read, and ends with it.
    waiter: Task<()>,
    /// Waits until the user has signed in to another PC.
    signing_in: Task<()>,
    /// The user chose to go on waiting for a slow place.
    is_patient: bool,
    /// The rows took the place of placeholders, so they come up a little.
    rises: bool,
    /// How many folders this pane has opened. Each one may come up once.
    loads: usize,
    /// Later changes will not appear by themselves.
    not_watched: bool,
    rows: Rows,
    look: Look,
    /// The next rows are in another order, so their old scroll means nothing.
    look_changed: bool,

    selection: Selection,
    selected_size: u64,
    selected_sign: u64,
    /// How often the user has selected something here. New rows and what the app selects do not count.
    choices: usize,
    /// Every selected item is an archive.
    only_archives: bool,
    /// Exactly two folders are selected.
    two_folders: bool,
    /// Bytes of everything in the Recycle Bin. Zero in a folder, where nothing shows it.
    bin_size: u64,
    /// Whether an item that is shown has the keyboard.
    has_focused_row: bool,
    jump: Jump,
    /// The scroll and selection to put back once the rows are here.
    restore: Option<(f32, SavedSelection)>,
    /// Items to select when the last of them appears, and whether to rename it.
    awaited: Option<(Vec<String>, bool)>,

    scroll: UniformListScrollHandle,
    /// How large the list was drawn. Icons and columns of names need it to know how many fit.
    width: f32,
    height: f32,
    view_as: ViewAs,
    /// How large the icons are, also while there are none.
    icon_size: f32,
    /// How high a row and how large its text is.
    row: f32,
    text: f32,
    /// How many lines each name has room for. More than one only below icons.
    name_lines: usize,
    chosen: Chosen,
    /// The settings when this view last looked at them. Only what changed since then is taken over.
    seen: Settings,
    /// One of two folders side by side. It leaves out the column names and the type.
    is_split: bool,
    /// Saves the size of the icons and the columns when they have come to rest.
    saver: Option<Task<()>>,
    /// The columns beside the names, in their order.
    columns: Vec<ColumnView>,
    /// Finds how wide the columns have to be.
    fitter: Task<()>,
    clock_offset: i64,
    /// The look is the one of the photos.
    has_gallery_look: bool,

    git: Git,
    pictures: Pictures,
    clouds: Clouds,
    sums: Sums,
    details: Details,
    added: AddedColumns,
    filter: Option<FilterBar>,
    pick: Option<PickBar>,
    renaming: Option<Renaming>,
    /// This item gets another name now, but the rows still show the old one. A new item can have that name by then.
    renamed: Option<usize>,
    pointer: Pointer,
    /// Where the view of the open folder comes from.
    origin: Origin,
    parents: Parents,
    _release: Subscription,
}

impl FolderView {
    pub fn new(place: Place, run: Run, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let engine = Backend::engine(cx);
        let settings = engine.settings.read(Settings::clone);
        let sizes = sizes(cx);
        let mut view = Self {
            place,
            run,
            focus: cx.focus_handle(),
            window: window.window_handle(),
            folder: None,
            reader: Task::ready(()),
            state: State::Loading { waited: None },
            waiter: Task::ready(()),
            signing_in: Task::ready(()),
            is_patient: false,
            rises: false,
            loads: 0,
            not_watched: false,
            rows: Rows::default(),
            look: settings::look_of(&settings),
            look_changed: false,
            selection: Selection::default(),
            selected_size: 0,
            selected_sign: 0,
            choices: 0,
            only_archives: false,
            two_folders: false,
            bin_size: 0,
            has_focused_row: false,
            jump: Jump::default(),
            restore: None,
            awaited: None,
            scroll: UniformListScrollHandle::new(),
            // A guess until the first frame.
            width: 800.,
            height: 600.,
            view_as: settings.open_as,
            icon_size: settings::icons_of(&settings),
            row: sizes.row,
            text: sizes.text,
            name_lines: 1,
            chosen: Chosen::read(&settings),
            columns: settings.columns.clone(),
            seen: settings,
            is_split: false,
            saver: None,
            fitter: Task::ready(()),
            clock_offset: engine.files.clock_offset(),
            has_gallery_look: false,
            sums: Sums::default(),
            details: Details::default(),
            added: AddedColumns::default(),
            git: Git::default(),
            pictures: Pictures::default(),
            clouds: Clouds::default(),
            filter: None,
            pick: None,
            renaming: None,
            renamed: None,
            pointer: Pointer::default(),
            origin: Origin::default(),
            parents: Parents::default(),
            _release: cx.on_release(|this, cx| {
                this.save_now(cx);
                this.pictures.clear(None, cx);
            }),
        };
        view.look_for_place();
        view.load(window, cx);
        view
    }

    /// Shows `visit.place`, then puts back its scroll and selection.
    pub fn open(&mut self, visit: &Visit, window: &mut Window, cx: &mut Context<Self>) {
        self.save_now(cx);
        self.place = visit.place.clone();
        self.look_for_place();
        self.restore = Some((visit.scroll, visit.selection.clone()));
        self.awaited = None;
        self.look.filter.clear();
        self.look.open.clear();
        self.look.is_flat = false;
        self.parents.stays = self.view_as == ViewAs::Columns;
        self.filter = None;
        self.pick = None;
        self.renaming = None;
        self.pointer = Pointer::default();
        self.load(window, cx);
    }

    /// The scroll and selection to keep in the history when leaving.
    pub fn position(&self) -> (f32, SavedSelection) {
        // Not put back yet, because the folder is still being read or could not be.
        if let Some(waiting) = &self.restore {
            return waiting.clone();
        }
        // It is put back by name, and those of other folders may be the same.
        let is_alone = self.look.open.is_empty() && !self.look.is_flat;
        let saved = if is_alone { self.selection.save(&self.rows.items) } else { SavedSelection::default() };
        (self.scrolled(), saved)
    }

    /// Selects this item by its name when it appears, and scrolls to it. With `rename`, starts renaming it.
    pub fn select_name(&mut self, name: String, rename: bool, cx: &mut Context<Self>) {
        self.await_names(vec![name], rename, cx);
    }

    /// The same for several items. The first one shown is scrolled to.
    pub fn select_names(&mut self, names: Vec<String>, cx: &mut Context<Self>) {
        self.await_names(names, false, cx);
    }

    fn await_names(&mut self, names: Vec<String>, rename: bool, cx: &mut Context<Self>) {
        // Work that ends now must not take away the name the user is typing, or is about to type.
        let is_naming = self.renaming.is_some() || matches!(self.awaited, Some((_, true)));
        if is_naming && !rename {
            return;
        }
        self.restore = None;
        self.awaited = Some((names, rename));
        let (this, window) = (cx.weak_entity(), self.window);
        cx.defer(move |cx| {
            // The window or the pane may be closing. Then there is nothing to select.
            let _ = window.update(cx, |_, window, cx| this.update(cx, |this, cx| this.find_awaited(window, cx)));
        });
    }

    /// Tells the view whether another folder is shown beside it.
    pub fn set_split(&mut self, is_split: bool, cx: &mut Context<Self>) {
        if self.is_split != is_split {
            self.keep_first_row(|this| this.is_split = is_split);
            self.parents_follow(cx);
            cx.notify();
        }
    }

    /// Puts the keyboard in the list.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
    }

    /// Call it whenever the user has selected something else.
    fn selection_changed(&mut self, cx: &mut Context<Self>) {
        self.choices += 1;
        self.count_selected(cx);
    }

    /// Call it after every other change of the rows, so the status bar never has to count.
    fn count_selected(&mut self, cx: &mut Context<Self>) {
        let mut sign = DefaultHasher::new();
        self.selected_size = 0;
        for item in self.selection.selected(&self.rows.visible) {
            let (folder, item) = (self.rows.below.folder(item), &self.rows.items[item]);
            self.selected_size += item.size;
            (folder, &item.name, item.size, item.modified).hash(&mut sign);
        }
        self.selected_sign = sign.finish();
        let mut selected = self.selection.selected(&self.rows.visible);
        self.only_archives = self.selection.count() > 0 && selected.all(|item| self.is_archive(item));
        self.two_folders = self.two_selected().is_some_and(|two| two.iter().all(|(_, kind)| *kind == ItemKind::Folder));
        self.has_focused_row = self.selection.focused_row(&self.rows.visible).is_some();
        cx.notify();
    }

    /// Asks the engine for rows in the current look.
    fn look_again(&mut self, cx: &mut Context<Self>) {
        self.look_changed = true;
        self.rises = false;
        self.origin.has_asked |= self.origin.source.is_none();
        if let Some(folder) = &self.folder {
            folder.look(self.look.clone());
        } else if self.rows.is_last_known || self.not_watched && self.state == State::Ready {
            // Reading was stopped halfway, and only the engine can bring the rows in another order.
            let (this, window) = (cx.weak_entity(), self.window);
            cx.defer(move |cx| {
                // The window or the pane may be closing.
                let _ = window.update(cx, |_, window, cx| this.update(cx, |this, cx| this.load(window, cx)));
            });
        }
        cx.notify();
    }

    /// Asks the window. It may read this view to answer, so it runs once we are done.
    fn ask(&self, command: Command, window: &Window, cx: &mut App) {
        let run = self.run.clone();
        window.defer(cx, move |window, cx| run(command, window, cx));
    }

    /// The full path of an item, by its position in the item list.
    fn path(&self, item: usize) -> Option<ItemPath> {
        match &self.place {
            Place::Folder(folder) => {
                let name = &self.rows.items.get(item)?.name;
                Some(folder.join(self.rows.below.folder(item)).join(name))
            }
            Place::RecycleBin | Place::Photos | Place::List(_) => self.rows.bin.get(item).map(|item| item.path.clone()),
            Place::Home | Place::Settings | Place::Tool(_) => None,
        }
    }

    fn is_folder(&self, item: usize) -> bool {
        self.rows.items.get(item).is_some_and(|item| item.kind == ItemKind::Folder)
    }

    /// A file that opens like a folder. On a server it would have to come here first, so there it opens like others.
    fn is_archive(&self, item: usize) -> bool {
        if matches!(&self.place, Place::Folder(folder) if is_remote(folder)) {
            return false;
        }
        let item = self.rows.items.get(item).filter(|item| item.kind == ItemKind::File);
        item.is_some_and(|item| is_archive(Path::new(&item.name)))
    }

    /// In an archive that cannot be changed.
    fn is_read_only(&self) -> bool {
        self.rows.archive.as_ref().is_some_and(|archive| !archive.can_change)
    }

    fn row_of(&self, item: usize) -> Option<usize> {
        self.rows.visible.iter().position(|&other| other == item)
    }
}

impl Focusable for FolderView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for FolderView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.find_added();
        let list = self.list(window, cx).into_any_element();
        let list = self.with_parents(list, cx);
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .text_size(px(self.text))
            .line_height(relative(TEXT_LINE))
            .children(self.filter.as_ref().map(|bar| self.filter_bar(bar, window, cx)))
            .children(self.pick.as_ref().map(|bar| self.pick_bar(bar, cx)))
            .children(self.has_header().then(|| self.header(cx)))
            .child(list)
            .children(self.slow_note(cx))
            .children(self.below_note(cx))
            .children(self.last_known_note(cx))
            .children((self.not_watched && !self.rows.is_last_known).then(|| self.note("files.not_watched", cx)))
            .children(self.moving_line(cx))
            .children(self.drop_label(cx))
            .on_key_down(cx.listener(Self::key_down))
    }
}
