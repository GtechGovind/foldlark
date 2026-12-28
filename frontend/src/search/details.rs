//! The part beside the list, about the selected result, and the pictures of all results.

use std::time::SystemTime;

use backend_core::{actions::ActionId, items::ItemKind};
use backend_engine::search::Found;
use gpui::{
    AnyElement, App, Context, Div, FontWeight, IntoElement, Pixels, SharedString, Stateful, div, img, prelude::*, px,
};

use super::{
    Palette,
    results::Choice,
    view::DETAILS_HEIGHT,
    words::{changed, reason_key},
};
use crate::{
    app::Command,
    files::file_icon,
    tools,
    ui::{
        controls::pressable,
        icons::{self, icon},
        text::{size, t},
        theme::{colors, letters, sizes},
    },
};

impl Palette {
    /// Beside the list: more about the selected result, and what can be done with it.
    pub fn details(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (choice, colors) = (self.selected()?, colors(cx));
        let about = match choice {
            Choice::Command(_, Some(needs)) | Choice::Own(_, Some(needs)) => t(reason_key(*needs)).into(),
            Choice::File(found) => about_file(found),
            _ => choice.kind_name().into(),
        };
        let is_command = matches!(choice, Choice::Command(..) | Choice::Own(..));
        let open = t(if is_command { "search.run" } else { "search.open" });
        let look = match (choice, &self.cover) {
            (Choice::File(_), Some(cover)) => cover.clone().into_any_element(),
            // The look inside follows in a moment.
            (Choice::File(_), None) => div().into_any_element(),
            _ => self.picture_of(choice, px(64.), cx),
        };
        let open_it = |id: &'static str, sign, label, keys: String, reveal| {
            let shown = choice.clone();
            line(id, sign, label, keys, cx)
                .on_click(cx.listener(move |this, _, window, cx| this.choose(shown.clone(), reveal, window, cx)))
        };
        let with_path = |id: &'static str, sign, label, keys: String, command: fn(_) -> Command| {
            line(id, sign, label, keys, cx).on_click(cx.listener(move |this, _, window, cx| {
                if let Some(path) = this.selected_path() {
                    this.finish(command(path), window, cx);
                }
            }))
        };
        let (enter, ctrl, shift) = (t("window.key.enter"), t("window.key.ctrl"), t("window.key.shift"));
        Some(
            div()
                .w(letters(300., cx))
                .max_h(px(DETAILS_HEIGHT - 22.))
                .flex_none()
                .overflow_hidden()
                .flex()
                .flex_col()
                .gap(px(14.))
                .mt(px(8.))
                .mr(px(14.))
                .mb(px(14.))
                .p(px(16.))
                .rounded(px(14.))
                .bg(colors.background)
                .child(
                    div()
                        // In a low window the picture gives way, not what can be done.
                        .h(px(148.))
                        .min_h(px(60.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(10.))
                        .bg(colors.panel)
                        .child(look),
                )
                .child(
                    div()
                        .flex_none()
                        .child(
                            div()
                                .truncate()
                                .text_size(letters(16., cx))
                                .font_weight(FontWeight(660.))
                                .child(choice.name().to_owned()),
                        )
                        .child(div().truncate().text_color(colors.muted).child(about)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .when(!choice.is_blocked(), |list| {
                            list.child(open_it("open", "window", open, enter.into(), false))
                        })
                        .when(matches!(choice, Choice::File(_)), |list| {
                            let reveal =
                                open_it("reveal", "folder-open", t("search.reveal"), format!("{ctrl} {enter}"), true);
                            let copy_keys = format!("{ctrl} {shift} C");
                            let space = t("window.key.space").to_owned();
                            list.child(reveal)
                                .child(with_path("copy", "link", t("search.copy_path"), copy_keys, Command::CopyPath))
                                .child(with_path("preview", "eye", t("search.preview"), space, Command::Preview))
                        }),
                ),
        )
    }

    pub fn picture_of(&self, choice: &Choice, size: Pixels, cx: &App) -> AnyElement {
        let colors = colors(cx);
        // Lines are drawn smaller than pictures, in the same room.
        let line = |name, color: gpui::Rgba| {
            div()
                .size(size)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(icon(name, size * (22. / 28.)).text_color(color))
                .into_any_element()
        };
        match choice {
            Choice::Command(action, needs) => {
                line(sign_of(action.id), if needs.is_some() { colors.muted } else { colors.text })
            }
            Choice::Own(_, needs) => line("code", if needs.is_some() { colors.muted } else { colors.text }),
            Choice::Page(_) => line("gear", colors.text),
            Choice::List(list) => div()
                .size(size)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(tools::sign(list, f32::from(size) * (22. / 28.), cx))
                .into_any_element(),
            Choice::Workspace(_) => line("tab", colors.text),
            Choice::Words(_) => line("history", colors.text),
            Choice::App(app) => match self.icons.get(&app.launch_id) {
                Some(Some(icon)) => img(icon.clone()).size(size).flex_none().into_any_element(),
                _ => line("grid", colors.muted),
            },
            Choice::File(found) if found.item.kind == ItemKind::Folder => icons::folder(size, cx).into_any_element(),
            Choice::File(found) => file_icon(&found.path, size.into(), cx),
        }
    }
}

/// Something to do with the selected result, with its key.
fn line(id: &'static str, sign: &'static str, label: &'static str, keys: String, cx: &App) -> Stateful<Div> {
    let colors = colors(cx);
    pressable(id, label, cx)
        .aria_keyshortcuts(keys.clone())
        .h(px(34.))
        .mx(px(-8.))
        .px(px(7.))
        .gap(px(12.))
        .rounded(px(8.))
        .cursor_pointer()
        .hover(move |line| line.bg(colors.line))
        .child(icon(sign, px(18.)).text_color(colors.text))
        .child(div().flex_1().font_weight(FontWeight(520.)).child(label))
        .child(div().text_size(px(sizes(cx).text - 1.)).text_color(colors.muted).child(keys))
}

/// Such as "64 KB, changed 2 hours ago".
fn about_file(found: &Found) -> SharedString {
    let item = &found.item;
    let first = if item.kind == ItemKind::Folder { t("search.kind.folder").into() } else { size(item.size) };
    match item.modified {
        Some(time) => format!("{first}, {}", changed(time, SystemTime::now())).into(),
        None => first.into(),
    }
}

/// The icon of a command. Those without one of their own look like something to type.
pub fn sign_of(action: ActionId) -> &'static str {
    match action {
        ActionId::OpenSettings => "gear",
        ActionId::ShowHelp => "help",
        ActionId::GoHome => "home",
        ActionId::ConnectToServer => "network",
        ActionId::GoBack => "back",
        ActionId::GoForward => "forward",
        ActionId::GoUp => "up",
        ActionId::OpenStack => "down",
        ActionId::Refresh => "refresh",
        ActionId::NewWindow => "window",
        ActionId::NewPrivateWindow => "lock",
        ActionId::NewTab => "plus",
        ActionId::ReopenTab | ActionId::BringBackSession => "history",
        ActionId::FindVisited => "clock",
        ActionId::NextTab | ActionId::MoveTabRight | ActionId::Redo => "forward",
        ActionId::PreviousTab | ActionId::MoveTabLeft => "back",
        ActionId::MoveTabToWindow | ActionId::OpenInNewTab => "window",
        ActionId::SwitchPane | ActionId::ShowDetails => "panel",
        ActionId::CloseTab => "close",
        ActionId::SplitPanes => "split",
        ActionId::OpenPhotos => "image",
        ActionId::ImportPhotos => "download",
        ActionId::SplitDown => "split-down",
        ActionId::ShowTerminal => "terminal",
        ActionId::SaveWorkspace | ActionId::RenameWorkspace | ActionId::RemoveWorkspace => "tab",
        ActionId::OpenRecycleBin | ActionId::EmptyRecycleBin | ActionId::Delete => "trash",
        ActionId::DeleteForever => "shredder",
        ActionId::ViewDetails | ActionId::ViewBelow => "list",
        ActionId::ViewIcons | ActionId::ViewTiles => "grid",
        ActionId::ViewNames | ActionId::ViewColumns | ActionId::FitColumns => "columns",
        ActionId::ViewSameContent => "copy",
        ActionId::ViewEverywhere => "monitor",
        ActionId::ViewFlat | ActionId::FoldersFirst => "folder",
        ActionId::ResetView => "refresh",
        ActionId::LargerIcons => "zoom-in",
        ActionId::SmallerIcons => "zoom-out",
        ActionId::SortByName | ActionId::GroupByName => "sort-name",
        ActionId::SortByDate | ActionId::GroupByDate => "calendar",
        ActionId::SortByType | ActionId::GroupByType => "shapes",
        ActionId::SortBySize | ActionId::GroupBySize => "ruler",
        ActionId::FoldGroups => "chevron-down",
        ActionId::FilterFolder => "filter",
        ActionId::ShowEndings => "tag",
        ActionId::ShowChecksums => "qr",
        ActionId::SelectAll | ActionId::InvertSelection => "check-circle",
        ActionId::ClearSelection => "close",
        ActionId::Open | ActionId::ShowInExplorer => "folder-open",
        ActionId::GoToTarget | ActionId::CopyPath => "link",
        ActionId::CheckForViruses => "shield",
        ActionId::OpenTerminalAsAdmin => "shield-user",
        ActionId::OlderVersions => "history",
        ActionId::ShowProperties => "info",
        ActionId::ExtractHere | ActionId::ExtractToFolder | ActionId::ExtractSmart | ActionId::ExtractTo => "zip",
        ActionId::MakeArchive | ActionId::TestArchive => "zip",
        ActionId::Share => "share",
        ActionId::Preview | ActionId::ShowHidden | ActionId::ShowSystem => "eye",
        ActionId::Pin | ActionId::PinTab => "pin",
        ActionId::Cut => "cut",
        ActionId::PasteSpecial | ActionId::MakeLink => "link",
        ActionId::FolderFromSelection => "folder-plus",
        ActionId::Copy | ActionId::CopyTo | ActionId::CopyToOtherPane | ActionId::DuplicateTab => "copy",
        ActionId::MoveTo | ActionId::MoveToOtherPane => "move",
        ActionId::Paste => "paste",
        ActionId::Rename | ActionId::EditAddress => "edit",
        ActionId::NewFolder => "folder-plus",
        ActionId::NewFile => "file-plus",
        ActionId::Undo | ActionId::RestoreFromBin => "undo",
        ActionId::ShowUndoHistory => "history",
        ActionId::ShowCommands => "search",
        ActionId::OpenWith => "grid",
        ActionId::OpenInEditor => "code",
        ActionId::PutOnShelf | ActionId::ShowShelf => "shelf",
        ActionId::SwapPanes => "replace",
        ActionId::OpenPin1
        | ActionId::OpenPin2
        | ActionId::OpenPin3
        | ActionId::OpenPin4
        | ActionId::OpenPin5
        | ActionId::OpenPin6
        | ActionId::OpenPin7
        | ActionId::OpenPin8
        | ActionId::OpenPin9 => "pin",
        ActionId::SelectMatching | ActionId::SelectNext | ActionId::SelectPrevious => "check",
        ActionId::SelectFirst => "up",
        ActionId::SelectLast => "down",
        ActionId::CopyName
        | ActionId::CopyPathQuoted
        | ActionId::CopyPathRelative
        | ActionId::CopyPathNetwork
        | ActionId::CopyPathLinux
        | ActionId::CopyPathWeb => "link",
        ActionId::Checksums => "binary",
        ActionId::ChangePictures => "image",
        ActionId::SplitInto10Mb | ActionId::SplitInto100Mb | ActionId::SplitInto1Gb | ActionId::SplitInto4Gb => "cut",
        ActionId::JoinParts => "file-plus",
        ActionId::FolderRules => "filter",
        ActionId::EditCommands => "gear",
        ActionId::SaveListAsText | ActionId::SaveListAsCsv | ActionId::SaveListAsJson | ActionId::PrintList => "list",
        ActionId::FindDuplicates => "copy",
        ActionId::Compare => "split",
        ActionId::SyncFolders => "refresh",
        _ => "terminal",
    }
}
