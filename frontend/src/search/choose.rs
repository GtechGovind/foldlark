//! What is chosen in the box, and what happens with it.

use backend_core::{
    items::ItemPath,
    navigation::Place,
    organise::{Listed, LookFor},
    search::Words,
};
use backend_engine::search::Scope;
use gpui::{Context, ScrollStrategy, SharedString, Window};

use super::{
    Palette, RECENT,
    results::{Choice, Kind},
    words,
};
use crate::app::{Command, Organising};

impl Palette {
    pub(super) fn selected(&self) -> Option<&Choice> {
        self.rows.get(self.selected)?.choice()
    }

    /// Moves the selection by some results. Titles are passed over.
    pub(super) fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let choices: Vec<usize> = (0..self.rows.len()).filter(|at| self.rows[*at].choice().is_some()).collect();
        let now = choices.partition_point(|at| *at < self.selected);
        let is_first = self.selected().is_none();
        let Some(last) = choices.len().checked_sub(1) else { return };
        let to = match by {
            // One step at the end goes around to the other end. Larger steps stop there.
            1 if now >= last || is_first => 0,
            -1 if now == 0 => last,
            _ => now.saturating_add_signed(by).min(last),
        };
        (self.selected, self.moved, self.message) = (choices[to], true, None);
        // The title above the first result comes into view with it.
        let show = if to == 0 { 0 } else { self.selected };
        self.scroll.scroll_to_item(show, ScrollStrategy::Nearest);
        self.look_inside(cx);
        cx.notify();
    }

    /// Enter, or Ctrl Enter to `reveal`.
    pub(super) fn enter(&mut self, reveal: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_job.is_some() && self.files_state.is_none() && !self.moved {
            self.enter_waits = Some(reveal);
        } else {
            self.open_selected(reveal, window, cx);
        }
    }

    pub(super) fn open_selected(&mut self, reveal: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(choice) = self.selected().cloned() {
            self.choose(choice, reveal, window, cx);
        }
    }

    pub(super) fn select(&mut self, choice: &Choice, cx: &mut Context<Self>) {
        let key = choice.key();
        if let Some(at) = self.rows.iter().position(|row| row.choice().is_some_and(|other| other.key() == key)) {
            (self.selected, self.moved, self.message) = (at, true, None);
            self.look_inside(cx);
            cx.notify();
        }
    }

    /// Selects and opens a result, or shows a file in its folder.
    pub(super) fn choose(&mut self, choice: Choice, reveal: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.select(&choice, cx);
        match choice {
            Choice::Command(_, Some(needs)) | Choice::Own(_, Some(needs)) => {
                self.message = Some(words::reason_key(needs));
                cx.notify();
            }
            Choice::Command(action, None) => self.finish(Command::Action(action.id), window, cx),
            Choice::Own(command, None) => self.finish(Command::RunOwn(command), window, cx),
            Choice::Workspace(name) => self.finish(Command::OpenWorkspace(name.into()), window, cx),
            Choice::App(app) => self.finish(Command::StartApp(app.launch_id), window, cx),
            Choice::Page(page) => self.finish(Command::OpenSettingsPage(page.address), window, cx),
            Choice::List(list) => self.finish(Command::Go(Place::List(Listed::Saved(list.id))), window, cx),
            Choice::File(found) => self.open_file(found.path, reveal, window, cx),
            Choice::Words(words) => self.set_text(words, window, cx),
        }
    }

    /// What would be saved or opened as a folder now. Only files can be found again, not apps or commands.
    pub(super) fn to_save(&self, cx: &Context<Self>) -> Option<LookFor> {
        let words = self.text.trim();
        if words.is_empty() || !Kind::is_on_disk(Words::parse(words).as_ref()) {
            return None;
        }
        let folder = match self.scope(cx) {
            Scope::Everywhere => None,
            Scope::Folder(folder) | Scope::Below(folder) => Some(folder),
        };
        Some(LookFor { words: words.to_owned(), folder })
    }

    /// Shows all results in the pane, where everything can be done with them.
    pub(super) fn open_as_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(search) = self.to_save(cx) {
            self.finish(Command::Go(Place::List(Listed::Found(search))), window, cx);
        }
    }

    pub(super) fn save_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(search) = self.to_save(cx) {
            self.finish(Command::Organise(Organising::SaveSearch(search)), window, cx);
        }
    }

    /// The file or folder that is selected, for what can be done with a path.
    pub(super) fn selected_path(&self) -> Option<ItemPath> {
        match self.selected()? {
            Choice::File(found) => Some(found.path.clone()),
            _ => None,
        }
    }

    /// Keeps the words that led to something.
    pub(super) fn remember(&mut self) {
        let words: SharedString = self.text.trim().to_owned().into();
        if !words.is_empty() {
            self.recent.retain(|old| *old != words);
            self.recent.insert(0, words);
            self.recent.truncate(RECENT);
        }
    }

    /// Closes the box and lets the window do the rest.
    pub(super) fn finish(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        self.remember();
        self.close(window, cx);
        let run = self.run.clone();
        // Later, because the window may ask this box something while it runs the command.
        window.defer(cx, move |window, cx| run(command, window, cx));
    }
}
