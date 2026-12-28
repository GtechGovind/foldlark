//! Dragging files out of the list, and dropping files on it or on one of its folders.

use std::{path::Path, sync::Arc};

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::{Job, events},
    navigation::{Place, address_parts, is_remote},
    operations::check_target,
};
use backend_engine::{
    archives::may_be_inside,
    shell::{Dragged, Shell},
};
use gpui::{
    AnyElement, App, AsyncWindowContext, Context, DragMoveEvent, ExternalPaths, FontWeight, Global, InteractiveElement,
    IntoElement, Modifiers, ObjectFit, ParentElement, Pixels, Point, RenderImage, Role, StatefulInteractiveElement,
    Styled, StyledImage, Window, anchored, deferred, div, img, point, prelude::FluentBuilder, px,
};

use crate::files::{
    FolderView, draw::icons::kind_icon, draw::pictures::key_in, draw::states::State, input::inner_drag::InnerDrag,
    words::Kind,
};
use crate::{
    app::{Backend, Command, FileWork, Run},
    menus,
    ui::{
        text::{number, t, t_with},
        theme::{colors, letters, shadow},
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

/// Set while Windows drags our own files, so a drop knows they are ours. For files that were taken out of an
/// archive it has their places in there, because the copies that Windows drags mean nothing to the user.
struct OwnDrag(Option<Vec<ItemPath>>);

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
    /// To a program, which opens them.
    Give,
}

/// Files that take other files. Windows starts them with what is dropped on them.
const PROGRAMS: [&str; 5] = ["bat", "cmd", "com", "exe", "lnk"];

/// Files held over the pane, and what letting go would do.
pub struct Over {
    pub at: Point<Pixels>,
    /// The folder or program they are over, by its position in the item list.
    pub folder: Option<usize>,
    /// Why they cannot be dropped here, as a key of the language file.
    pub how: Result<How, &'static str>,
    /// How many files, the name of the first, and its picture if this pane has one.
    count: usize,
    first: String,
    picture: Option<Arc<RenderImage>>,
}

/// Hands files to Windows until the user lets go.
pub fn drag_files(files: Vec<ItemPath>, run: Run, window: &Window, cx: &mut App) {
    let shell = Backend::engine(cx).shell;
    // Not inside an event: Windows runs its own loop here, and the window has to keep drawing.
    let dragging = window.spawn(cx, async move |cx| {
        let dragged = drag(shell, &files, None, cx);
        if dragged == Dragged::WantsMove {
            // To the Recycle Bin, in case the other app's copy is not complete after all. A closed window has
            // nobody to ask, and then the files stay.
            let _ = cx.update(|window, cx| {
                run(Command::Work(FileWork::Delete { items: files, forever: false }), window, cx);
            });
        }
    });
    dragging.detach();
}

impl FolderView {
    /// Hands the selected files to Windows until the user lets go.
    pub(in crate::files) fn drag_out(&mut self, window: &Window, cx: &mut Context<Self>) {
        let files = self.selected();
        if files.is_empty() || !matches!(self.place, Place::Folder(_) | Place::Photos | Place::List(_)) {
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
        let files = named(event.drag(cx), cx);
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
        let inner = cx.try_global::<InnerDrag>();
        let own = cx.try_global::<OwnDrag>();
        let origin = if inner.is_some_and(|drag| drag.is_packed) || own.is_some_and(|drag| drag.0.is_some()) {
            Origin::Archive
        } else if inner.is_some() || own.is_some() {
            Origin::Ours
        } else {
            Origin::OtherApp
        };
        let over = is_here.then(|| self.over(files, at, window.modifiers(), origin));
        if over.is_some() || self.pointer.over.is_some() {
            self.pointer.over = over;
            cx.notify();
        }
    }

    fn over(&self, files: &[ItemPath], at: Point<Pixels>, keys: Modifiers, origin: Origin) -> Over {
        let folder = self
            .row_at(at)
            .map(|(row, _)| self.rows.visible[row])
            // A folder that is dragged itself is no target, so the drop goes to the list around it.
            .filter(|&item| {
                // A program cannot open what is still in an archive.
                let takes = self.takes_files(item) || (origin != Origin::Archive && self.is_program(item));
                takes && self.path(item).is_some_and(|path| !files.contains(&path))
            });
        let how = match self.target(folder) {
            Some(_) if self.is_read_only() => Err("files.drop.read_only"),
            Some(_) if folder.is_some_and(|item| self.is_program(item)) => Ok(How::Give),
            Some(to) => how(files, &to, keys, origin),
            None => Err("files.drop.not_here"),
        };
        let first = files.first().map_or("".as_ref(), |file| file.as_path());
        let within = match &self.place {
            Place::Folder(here) => first.parent().and_then(|folder| folder.strip_prefix(&**here).ok()),
            _ => None,
        };
        let name = name_of(first);
        let picture = within.and_then(|folder| self.pictures.get(key_in(folder, &name)).image());
        let first = name;
        Over { at, folder, how, count: files.len(), first, picture }
    }

    fn is_program(&self, item: usize) -> bool {
        let item = &self.rows.items[item];
        let is_named = || PROGRAMS.iter().any(|ending| ending.eq_ignore_ascii_case(item.ending()));
        self.rows.archive.is_none() && item.kind == ItemKind::File && is_named()
    }

    /// Folders, and archives on the disk.
    fn takes_files(&self, item: usize) -> bool {
        self.is_folder(item) || (self.rows.archive.is_none() && self.is_archive(item))
    }

    /// The folder, archive or program files would go to.
    pub(in crate::files) fn target(&self, folder: Option<usize>) -> Option<ItemPath> {
        match (&self.place, folder) {
            _ if matches!(self.state, State::Failed { .. }) => None,
            (Place::Folder(_) | Place::List(_), Some(item)) => self.path(item),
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
        let files = named(files, cx);
        self.hold_over(&files, window.mouse_position(), true, window, cx);
        let Some(over) = self.pointer.over.take() else { return };
        if let (Ok(how), Some(to)) = (over.how, self.target(over.folder)) {
            self.work(how, files, to, window, cx);
        }
    }

    pub(in crate::files) fn work(
        &self,
        how: How,
        items: Vec<ItemPath>,
        to: ItemPath,
        window: &mut Window,
        cx: &mut App,
    ) {
        if how == How::Move && are_in(&items, &to) {
            return;
        }
        let job = Job::start(events::DRAG_DROP);
        let count = items.len() as u64;
        let work = match how {
            How::Copy => FileWork::Copy { items, to },
            How::Move => FileWork::Move { items, to },
            How::Link => FileWork::Link { items, to },
            How::Give => {
                menus::give(items, to, self.run.clone(), window, cx);
                return job.done(Some(count));
            }
        };
        self.ask(Command::Work(work), window, cx);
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
            Ok(How::Give) => t_with("files.drop.give", name),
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
                        .text_size(letters(12.5, cx))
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
    let whole = || address_parts(folder).pop().map(|part| part.name).unwrap_or_default();
    folder.file_name().map_or_else(whole, |name| name.to_string_lossy().into_owned())
}

/// Drags `files` until the user lets go. `packed` are their places in an archive.
fn drag(shell: Shell, files: &[ItemPath], packed: Option<Vec<ItemPath>>, cx: &mut AsyncWindowContext) -> Dragged {
    if cx.update(|_, cx| cx.set_global(OwnDrag(packed))).is_err() {
        return Dragged::Nothing;
    }
    let dragged = drag_with_windows(shell, files);
    // Also when the pane is closed by now, or files of other apps would count as ours and be moved.
    (**cx).update(|cx| {
        if cx.has_global::<OwnDrag>() {
            cx.remove_global::<OwnDrag>();
        }
    });
    dragged
}

/// Items of an archive that were dragged out of the window are on the disk now, and Windows takes the drag over.
/// False when the user has let go already.
pub fn packed_files_ready(items: &[ItemPath], files: Vec<ItemPath>, window: &Window, cx: &mut App) -> bool {
    if cx.try_global::<InnerDrag>().is_none_or(|drag| !drag.is_asked || drag.files != items) {
        return false;
    }
    let packed = cx.remove_global::<InnerDrag>().files;
    let shell = Backend::engine(cx).shell;
    // What the other app does with the copies does not matter to the archive.
    window.spawn(cx, async move |cx| drag(shell, &files, Some(packed), cx)).detach();
    true
}

/// The dropped files as the user knows them.
fn named(files: &ExternalPaths, cx: &App) -> Vec<ItemPath> {
    let packed = cx.try_global::<OwnDrag>().and_then(|drag| drag.0.clone());
    packed.unwrap_or_else(|| files.paths().to_vec())
}

/// The dropped files, or `None` when they come out of an archive and are on the disk only for a while.
pub fn dropped_on_disk(files: &ExternalPaths, cx: &App) -> Option<Vec<ItemPath>> {
    let is_packed = cx.try_global::<OwnDrag>().is_some_and(|drag| drag.0.is_some());
    (!is_packed).then(|| files.paths().to_vec())
}

/// Where dragged files come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Ours,
    Archive,
    OtherApp,
}

/// Ctrl copies, Shift moves and Alt makes shortcuts. Without a key it depends on where the files come from.
fn how(files: &[ItemPath], to: &Path, keys: Modifiers, origin: Origin) -> Result<How, &'static str> {
    if check_target(files, to).is_err() {
        return Err("files.drop.into_itself");
    }
    if origin == Origin::Archive {
        // Taking files out never changes the archive.
        return if are_in(files, to) { Err("files.drop.already_here") } else { Ok(How::Copy) };
    }
    let drive = |path: &Path| path.components().next().map(|drive| drive.as_os_str().to_ascii_uppercase());
    let how = if keys.alt {
        if is_remote(to) || may_be_inside(to) || files.iter().any(|file| is_remote(file)) {
            return Err("files.drop.no_link");
        }
        How::Link
    } else if keys.control {
        How::Copy
    } else if keys.shift
        || (origin == Origin::Ours && !may_be_inside(to) && files.iter().all(|file| drive(file) == drive(to)))
    {
        How::Move
    } else {
        // Files of another app are never moved unasked, because it may still need them. And an archive is most
        // often made to have a second copy.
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
