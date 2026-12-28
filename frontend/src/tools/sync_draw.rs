//! How the page for syncing two folders looks.

use std::ops::Range;

use backend_core::{
    items::ItemKind,
    operations::{
        compare::Side,
        sync::{Action, Asks, Change, Way},
    },
};
use backend_engine::sync::Plan;
use gpui::{
    AnyElement, App, Context, FocusHandle, Focusable, FontWeight, IntoElement, Render, SharedString, Task, Window, div,
    prelude::*, px,
};
use gpui_component::Disableable;

use super::{
    compare_draw::{about, cells},
    page::{self, file_name, foot, message, pane_head, pick, progress, reason},
    sync::{State, SyncView},
};
use crate::ui::{
    controls::{component_icon, icon_button, text_button},
    text::{number, size, t, t_with},
    theme::colors,
};

/// A longer name of a folder is cut short on the button for the way.
const LONGEST: usize = 24;

impl SyncView {
    /// The ways, such as "Design to Archive".
    fn ways(&self) -> Vec<(Way, &'static str, SharedString)> {
        let short = |path| {
            let name = file_name(path);
            match name.char_indices().nth(LONGEST) {
                Some((end, _)) => format!("{}…", name[..end].trim_end()),
                None => name,
            }
        };
        let [left, right] = self.folders.each_ref().map(short);
        // Two equal names would not say which one changes.
        let to_right = if left == right {
            t("tools.sync.by_side").to_owned()
        } else {
            t_with("tools.sync.one_way", left).replacen("{}", &right, 1)
        };
        vec![
            (Way::ToRight, "tools.sync.one_way", to_right.into()),
            (Way::Both, "tools.sync.both_ways", t("tools.sync.both_ways").into()),
        ]
    }

    fn draw_lines(&mut self, lines: Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(plan) = &self.plan else { return Vec::new() };
        lines.filter_map(|at| Some(self.line(at, plan.changes.get(at)?, window, cx))).collect()
    }

    fn line(&self, at: usize, change: &Change, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let name = change.path.to_string_lossy().into_owned();
        let what = t(action(change.action));
        let is_folder = change.left.or(change.right).is_some_and(|stamp| stamp.kind == ItemKind::Folder);
        let sides = [change.left, change.right];
        let [left, right] = sides.map(|stamp| about(stamp, cx).join(", "));
        let follows = change.follows();
        let deletes = matches!(change.action, Action::Delete(_));
        let button = |id: &'static str,
                      sign: &'static str,
                      label: &'static str,
                      side: Option<Side>,
                      is_on: bool,
                      cx: &mut Context<Self>| {
            icon_button(
                (id, at),
                if is_on && deletes { "trash" } else { sign },
                t(if is_on { action(change.action) } else { label }),
            )
            .debug_selector(move || format!("{id}-{at}"))
            .size(px(32.))
            .when(is_on, |button| button.bg(colors.selected))
            .when(is_on && deletes, |button| button.text_color(colors.danger))
            // The keys do the same, so Tab goes past them.
            .tab_stop(false)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.rows.focus.focus(window, cx);
                this.choose(at, side, cx);
            }))
        };
        let buttons = [
            button("tool-left", "back", "tools.sync.to_left", Some(Side::Right), follows == Some(Side::Right), cx),
            button("tool-leave", "skip", "tools.sync.leave", None, change.action == Action::Leave, cx),
            button("tool-right", "forward", "tools.sync.to_right", Some(Side::Left), follows == Some(Side::Left), cx),
        ];
        let is_strong = matches!(change.action, Action::Ask(_));
        // The cells give it their own colour, so it has one inside.
        let says = div().child(
            div()
                .truncate()
                .when(is_strong || deletes, |text| text.font_weight(FontWeight(640.)))
                .when(is_strong, |text| text.text_color(colors.accent_text))
                .when(deletes, |text| text.text_color(colors.danger))
                .child(what),
        );
        self.rows
            .line(at, format!("{name}, {what}, {left}, {right}"), false, window, cx)
            .children(cells(
                &change.path,
                is_folder,
                says,
                div().flex().children(buttons),
                self.rows.are_wide().then_some(sides),
                cx,
            ))
            .into_any_element()
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let again = || {
            text_button("tool-again", t("tools.look_again"), false, cx)
                .icon(component_icon("refresh"))
                .on_click(cx.listener(|this, _, _, cx| this.look(cx)))
        };
        match &self.state {
            State::Looking(items) => {
                let stop = text_button("tool-stop", t("tools.stop"), false, cx)
                    .debug_selector(|| "tool-stop".into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this._work = Task::ready(());
                        this.state = State::Failed("stopped");
                        cx.notify();
                    }));
                progress(t_with("tools.duplicates.looking_at", number(*items as usize)), None, stop, cx)
                    .into_any_element()
            }
            // The panel of file work shows how far it is, and stops it.
            State::Running => message("refresh", t("tools.sync.running"), Vec::new(), cx).into_any_element(),
            State::Failed(code) => message("link-off", t(reason(code)), vec![again()], cx).into_any_element(),
            State::Empty(side) => {
                let says = match side {
                    Side::Left => "tools.sync.left_empty",
                    Side::Right => "tools.sync.right_empty",
                };
                let anew = text_button("tool-anew", t("tools.sync.anew"), false, cx)
                    .debug_selector(|| "tool-anew".into())
                    .on_click(cx.listener(|this, _, _, cx| this.begin_anew(cx)));
                message("unplugged", t(says), vec![again(), anew], cx).into_any_element()
            }
            State::Ready => match &self.plan {
                Some(plan) if !plan.changes.is_empty() => {
                    let list = self.rows.list(t("tools.sync"), plan.changes.len(), Self::draw_lines, cx);
                    list.px(page::beside_lines(self.is_alone)).into_any_element()
                }
                _ => message("check", t("tools.sync.same"), vec![again()], cx).into_any_element(),
            },
        }
    }

    /// What would happen, in words.
    fn foot(&self, plan: &Plan, cx: &mut Context<Self>) -> AnyElement {
        let sum = self.sum;
        let parts = [
            (sum.copied, "tools.sync.copied"),
            (sum.replaced, "tools.sync.replaced"),
            (sum.deleted, "tools.sync.deleted"),
            (sum.asked, "tools.sync.asked"),
            (plan.left_out as usize, "tools.compare.left_out"),
        ];
        let mut says: Vec<String> = parts
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, text)| t_with(text, number(count)))
            .collect();
        if sum.bytes > 0 {
            says.insert(1.min(says.len()), t_with("tools.sync.bytes", size(sum.bytes)));
        }
        let has_work = sum.copied + sum.replaced + sum.deleted > 0;
        let start = text_button("tool-run", t("tools.sync.start"), true, cx)
            .debug_selector(|| "tool-run".into())
            .disabled(!has_work)
            .on_click(cx.listener(|this, _, window, cx| this.start(window, cx)));
        foot(self.is_alone, says.join(" "), vec![start]).into_any_element()
    }
}

fn action(action: Action) -> &'static str {
    match action {
        Action::Copy(Side::Left) => "tools.sync.copy_left",
        Action::Copy(Side::Right) => "tools.sync.copy_right",
        Action::Replace(Side::Left) => "tools.sync.replace_left",
        Action::Replace(Side::Right) => "tools.sync.replace_right",
        Action::Delete(Side::Left) => "tools.sync.delete_left",
        Action::Delete(Side::Right) => "tools.sync.delete_right",
        Action::Ask(Asks::BothChanged) => "tools.sync.both_changed",
        Action::Ask(Asks::DeletedOn(Side::Left)) => "tools.sync.gone_left",
        Action::Ask(Asks::DeletedOn(Side::Right)) => "tools.sync.gone_right",
        Action::Ask(Asks::TargetNewer) => "tools.sync.target_newer",
        Action::Leave => "tools.sync.left_alone",
    }
}

impl Focusable for SyncView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.rows.focus.clone()
    }
}

impl Render for SyncView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let change = move |way, _: &mut Window, cx: &mut App| {
            view.update(cx, |this, cx| {
                // While it runs, another plan would be about files that change.
                if !matches!(this.state, State::Running) {
                    this.way = way;
                    this.look(cx);
                }
            });
        };
        let buttons = vec![
            pick(self.is_alone, "tools.sync.way", self.way, self.ways(), change, &self.run, cx),
            icon_button("tool-refresh", "refresh", t("tools.look_again"))
                .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)))
                .into_any_element(),
        ];
        let plan = self.plan.as_ref().filter(|plan| matches!(self.state, State::Ready) && !plan.changes.is_empty());
        let has_list = plan.is_some();
        let foot = plan.map(|plan| self.foot(plan, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(colors(cx).text)
            .on_key_down(cx.listener(Self::key))
            // Without the list the page itself has the keyboard, so that every shortcut still works.
            .when(!has_list, |page| page.track_focus(&self.rows.focus))
            .child(pane_head(self.is_alone, t("tools.sync"), Some(page::both(&self.folders).into()), buttons, cx))
            .child(self.body(cx))
            .children(foot)
    }
}
