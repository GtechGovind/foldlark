//! Dragging files out of the list, and dropping files on it or on one of its folders.

use std::{path::Path, sync::Arc};

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
    navigation::Place,
    operations::check_target,
};
use backend_engine::shell::{Dragged, Shell};
use gpui::{
    AnyElement, App, Context, DragMoveEvent, ExternalPaths, FontWeight, Global, InteractiveElement, IntoElement,
    Modifiers, ObjectFit, ParentElement, Pixels, Point, RenderImage, Role, StatefulInteractiveElement, Styled,
    StyledImage, Window, anchored, deferred, div, img, point, prelude::FluentBuilder, px,
};

use crate::files::{
    FolderView, draw::icons::kind_icon, draw::states::State, input::right_drag::RightDrag, words::Kind,
};
use crate::{
    app::{Backend, Command, FileWork, Run},
    ui::{
        text::{number, t, t_with},
        theme::{colors, shadow},
    },
};

#[cfg(not(test))]
fn drag_with_windows(shell: Shell, files: &[ItemPath]) -> Dragged {
    shell.drag(files)
}

/// No button is held in a test, so Windows would drop the files on whatever is under the real pointer.
#[cfg(test)]
fn drag_with_windows(_: Shell, _: &[ItemPath]) -> Dragged {
    Dragged::Nothing
}

/// Set while Windows drags our own files, so a drop knows they are ours.
struct OwnDrag;

impl Global for OwnDrag {}

#[cfg(test)]
pub fn is_own_drag(cx: &App) -> bool {
    cx.has_global::<OwnDrag>()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Copy,
    Move,
    Link,
}

/// Files held over the pane, and what letting go would do.
pub struct Over {
    pub at: Point<Pixels>,
    /// The folder row they are over, by its position in the item list.
    pub folder: Option<usize>,
    /// Why they cannot be dropped here, as a key of the language file.
    how: Result<How, &'static str>,
    /// How many files, the name of the first, and its picture if this pane has one.
    count: usize,
    first: String,
    picture: Option<Arc<RenderImage>>,
}

/// Hands files to Windows until the user lets go.
pub fn drag_files(files: Vec<ItemPath>, run: Run, window: &Window, cx: &mut App) {
    let shell = Backend::engine(cx).shell;
    // Not inside an event: Windows runs its own loop here, and the window has to keep drawing.
    let drag = window.spawn(cx, async move |cx| {
        if cx.update(|_, cx| cx.set_global(OwnDrag)).is_err() {
            return;
        }
        let dragged = drag_with_windows(shell, &files);
        // Also when the window is closed by now, or files of other apps would count as ours and be moved.
        (**cx).update(|cx| {
            if cx.has_global::<OwnDrag>() {
                cx.remove_global::<OwnDrag>();
            }
        });
        if dragged == Dragged::WantsMove {
            // To the Recycle Bin, in case the other app's copy is not complete after all. A closed window has
            // nobody to ask, and then the files stay.
            let _ = cx.update(|window, cx| {
                run(Command::Work(FileWork::Delete { items: files, forever: false }), window, cx);
            });
        }
    });
    drag.detach();
}

impl FolderView {
    /// Hands the selected files to Windows until the user lets go.
    pub(in crate::files) fn drag_out(&mut self, window: &Window, cx: &mut Context<Self>) {
        let files = self.selected();
        if files.is_empty() || !matches!(self.place, Place::Folder(_)) {
            return;
        }
        drag_files(files, self.run.clone(), window, cx);
    }

    /// Files are held over something that lies on this pane.
    pub fn files_elsewhere(&mut self, cx: &mut Context<Self>) {
        if self.pointer.over.take().is_some() {
            cx.notify();
        }
    }

    pub(in crate::files) fn files_over(
        &mut self,
        event: &DragMoveEvent<ExternalPaths>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let files = event.drag(cx).paths().to_vec();
        self.hold_over(&files, event.event.position, event.bounds.contains(&event.event.position), window, cx);
    }

    pub(in crate::files) fn hold_over(
        &mut self,
        files: &[ItemPath],
        at: Point<Pixels>,
        is_here: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let over = is_here.then(|| {
            self.over(files, at, window.modifiers(), cx.has_global::<OwnDrag>() || cx.has_global::<RightDrag>())
        });
        if over.is_some() || self.pointer.over.is_some() {
            self.pointer.over = over;
            cx.notify();
        }
    }

    fn over(&self, files: &[ItemPath], at: Point<Pixels>, keys: Modifiers, is_ours: bool) -> Over {
        let folder = self
            .row_at(at)
            .map(|(row, _)| self.rows.visible[row])
            // A folder that is dragged itself is no target, so the drop goes to the list around it.
            .filter(|&item| self.is_folder(item) && self.path(item).is_some_and(|path| !files.contains(&path)));
        let how = match self.target(folder) {
            Some(to) => how(files, &to, keys, is_ours),
            None => Err("files.drop.not_here"),
        };
        let first = files.first().map_or("".as_ref(), |file| file.as_path());
        let is_here = matches!(&self.place, Place::Folder(here) if first.parent() == Some(here));
        let first = name_of(first);
        let picture = if is_here { self.pictures.get(&first).image() } else { None };
        Over { at, folder, how, count: files.len(), first, picture }
    }

    /// The folder files would go to.
    pub(in crate::files) fn target(&self, folder: Option<usize>) -> Option<ItemPath> {
        match (&self.place, folder) {
            _ if matches!(self.state, State::Failed { .. }) => None,
            (Place::Folder(_), Some(item)) => self.path(item),
            (Place::Folder(here), None) => Some(here.clone()),
            _ => None,
        }
    }

    /// The folder row that files are held over.
    pub fn held_folder(&self) -> Option<ItemPath> {
        self.path(self.pointer.over.as_ref()?.folder?)
    }

    pub(in crate::files) fn is_drop_target(&self, item: usize) -> bool {
        self.pointer.over.as_ref().is_some_and(|over| over.folder == Some(item) && over.how.is_ok())
    }

    pub(in crate::files) fn files_dropped(
        &mut self,
        files: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let files = files.paths().to_vec();
        self.hold_over(&files, window.mouse_position(), true, window, cx);
        let Some(over) = self.pointer.over.take() else { return };
        if let (Ok(how), Some(to)) = (over.how, self.target(over.folder)) {
            self.work(how, files, to, window, cx);
        }
    }

    pub(in crate::files) fn work(&self, how: How, items: Vec<ItemPath>, to: ItemPath, window: &Window, cx: &mut App) {
        if how == How::Move && are_in(&items, &to) {
            return;
        }
        let job = Job::start(events::DRAG_DROP);
        let count = items.len() as u64;
        self.ask(
            Command::Work(match how {
                How::Copy => FileWork::Copy { items, to },
                How::Move => FileWork::Move { items, to },
                How::Link => FileWork::Link { items, to },
            }),
            window,
            cx,
        );
        job.done(Some(count));
    }

    /// The name of the open folder. Empty in the Recycle Bin.
    pub(in crate::files) fn place_name(&self) -> String {
        if let Place::Folder(here) = &self.place { name_of(here) } else { String::new() }
    }

    /// Says beside the pointer what letting go will do, and where.
    pub(in crate::files) fn drop_label(&self, cx: &App) -> Option<AnyElement> {
        let over = self.pointer.over.as_ref()?;
        let name = match (over.folder, &self.place) {
            (Some(item), _) => self.rows.items[item].name.clone(),
            _ => self.place_name(),
        };
        let text = match over.how {
            Ok(How::Copy) => t_with("files.drop.copy", name),
            Ok(How::Move) => t_with("files.drop.move", name),
            Ok(How::Link) => t_with("files.drop.link", name),
            Err(reason) => t(reason).to_owned(),
        };
        let colors = colors(cx);
        let what = if over.count == 1 { over.first.clone() } else { t_with("files.drop.items", number(over.count)) };
        let picture = match &over.picture {
            Some(image) => {
                img(image.clone()).w(px(40.)).h(px(30.)).rounded(px(5.)).object_fit(ObjectFit::Cover).into_any_element()
            }
            None => {
                let ending = Path::new(&over.first).extension().and_then(|ending| ending.to_str());
                kind_icon(ending.map_or(Kind::Folder, Kind::of_ending), 30., cx)
            }
        };
        let label = div()
            .id("drop-label")
            .role(Role::Status)
            .aria_label(text.clone())
            .max_w(px(320.))
            .flex()
            .items_center()
            .gap(px(12.))
            .pl(px(10.))
            .pr(px(14.))
            .py(px(9.))
            .rounded(px(13.))
            .bg(colors.panel)
            .shadow(shadow(true, cx))
            .child(div().flex_none().child(picture))
            .child(
                div().min_w_0().child(div().truncate().font_weight(FontWeight(640.)).child(what)).child(
                    div()
                        .truncate()
                        .text_size(px(12.5))
                        .text_color(colors.muted)
                        .when(over.how.is_err(), |text| text.text_color(colors.danger))
                        .child(text),
                ),
            );
        Some(
            deferred(anchored().position(over.at + point(px(16.), px(20.))).snap_to_window().child(label))
                .into_any_element(),
        )
    }
}

fn name_of(folder: &Path) -> String {
    folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned()
}

/// Ctrl copies, Shift moves and Alt makes shortcuts. Without a key it depends on where the files come from.
fn how(files: &[ItemPath], to: &Path, keys: Modifiers, is_ours: bool) -> Result<How, &'static str> {
    if check_target(files, to).is_err() {
        return Err("files.drop.into_itself");
    }
    let drive = |path: &Path| path.components().next().map(|drive| drive.as_os_str().to_ascii_uppercase());
    let how = if keys.alt {
        How::Link
    } else if keys.control {
        How::Copy
    } else if keys.shift || (is_ours && files.iter().all(|file| drive(file) == drive(to))) {
        How::Move
    } else {
        // Files of another app are never moved unasked, because it may still need them.
        How::Copy
    };
    if how == How::Move && are_in(files, to) { Err("files.drop.already_here") } else { Ok(how) }
}

/// Moving files to where they already are changes nothing.
fn are_in(files: &[ItemPath], folder: &Path) -> bool {
    files.iter().all(|file| file.parent() == Some(folder))
}

#[cfg(test)]
#[path = "../../../tests/unit/files/input/drag.rs"]
mod tests;
