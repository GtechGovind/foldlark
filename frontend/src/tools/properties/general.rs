//! The first page: what it is, where it is, how large, and its marks.

use std::time::SystemTime;

use backend_core::operations::edits::{Field, ON};
use backend_engine::properties::{About, LinkKind, Value};
use gpui::{Context, IntoElement, div, prelude::*, px};

use super::{
    Properties,
    draw::{fact, is_on, line},
    safety::warning,
};
use crate::{
    app::Backend,
    files::words::type_name,
    ui::{
        controls::switch,
        text::{number, size, t, t_with},
        theme::colors,
    },
    window::when,
};

const MARKS: [(Field, &str); 4] = [
    (Field::ReadOnly, "properties.read_only"),
    (Field::Hidden, "properties.hidden"),
    (Field::Compressed, "properties.compressed"),
    (Field::Encrypted, "properties.encrypted"),
];

impl Properties {
    pub(super) fn general(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let about = self.facts.as_ref().and_then(|facts| facts.about.clone());
        let mut lines = Vec::new();
        if let (Some(about), [path]) = (&about, self.items.as_slice()) {
            let ending = path.extension().unwrap_or_default().to_string_lossy();
            lines.push(("properties.kind", type_name(about.is_folder, &ending)));
        }
        if let Some(folder) = self.same_folder() {
            lines.push(("properties.place", folder));
        }
        if let Some((kind, to)) = about.as_ref().and_then(|about| about.link.as_ref()) {
            let label = match kind {
                LinkKind::Symbolic => "properties.link",
                LinkKind::Junction => "properties.junction",
            };
            lines.push((label, to.to_string_lossy().trim_start_matches(r"\\?\").to_owned()));
        }
        lines.push(("properties.size", self.size()));
        if self.facts.as_ref().is_some_and(|facts| facts.folders > 0) {
            lines.push(("properties.contents", self.count()));
        }
        let origin = self.facts.as_ref().and_then(|facts| facts.origin.as_ref());
        for (label, address) in [
            ("properties.origin.from", origin.and_then(|origin| origin.from.clone())),
            ("properties.origin.page", origin.and_then(|origin| origin.page.clone())),
        ] {
            lines.extend(address.map(|address| (label, address)));
        }
        if let Some(about) = &about {
            lines.extend(facts_of(about, Backend::engine(cx).files.clock_offset()));
        }
        lines.extend(self.storage());
        let lines = lines.into_iter().enumerate();
        // Two lines can have the same name, so the number tells them apart.
        let lines: Vec<_> = lines.map(|(at, (label, value))| div().id(at).child(fact(label, value, cx))).collect();
        let marks: Vec<_> = MARKS.iter().filter_map(|(field, label)| self.mark(field, label, cx)).collect();
        let blocked = self.blocked(cx);
        let warning = self.items.iter().find_map(|item| warning(item, cx));
        div()
            .children(warning)
            .children(lines)
            .child(div().h(px(10.)))
            .child(self.special(cx))
            .children(blocked)
            .children(marks)
    }

    /// How the one item is kept, when that is not the usual way.
    fn storage(&self) -> Vec<(&'static str, String)> {
        let Some(facts) = &self.facts else { return Vec::new() };
        let Some(about) = &facts.about else { return Vec::new() };
        let mut all = Vec::new();
        let mut add = |is_so: bool, text: String| {
            if is_so {
                all.push(("properties.storage", text));
            }
        };
        add(about.is_only_in_cloud, t("properties.storage.cloud").into());
        add(about.is_compressed && !about.is_folder, t("properties.storage.compressed").into());
        add(about.is_sparse, t("properties.storage.sparse").into());
        add(about.names > 1 && !about.is_folder, t_with("properties.storage.names", about.names));
        add(!facts.streams.is_empty(), t_with("properties.storage.streams", facts.streams.join(", ")));
        all
    }

    /// The folder that holds all of them.
    fn same_folder(&self) -> Option<String> {
        let folder = self.items.first()?.parent()?;
        self.items.iter().all(|item| item.parent() == Some(folder)).then(|| folder.display().to_string())
    }

    fn size(&self) -> String {
        let all = &self.contents;
        let bytes = number(usize::try_from(all.bytes).unwrap_or(usize::MAX));
        let exact = match all.bytes {
            // Such a size is in bytes already.
            ..1024 => size(all.bytes),
            _ => t_with("properties.size.exact", size(all.bytes)).replacen("{}", &bytes, 1),
        };
        match (all.is_done, all.is_part) {
            (false, _) => t_with("properties.size.counting", size(all.bytes)),
            (true, true) => t_with("properties.size.at_least", exact),
            (true, false) => exact,
        }
    }

    fn count(&self) -> String {
        let shown = |count: u64| number(usize::try_from(count).unwrap_or(usize::MAX));
        t_with("properties.contents.count", shown(self.contents.files)).replacen("{}", &shown(self.contents.folders), 1)
    }

    fn mark(&self, field: &Field, label: &'static str, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let now = self.now(field)?;
        let (this, field) = (cx.weak_entity(), field.clone());
        let change = move |is_on: bool, _: &mut gpui::Window, cx: &mut gpui::App| {
            let wanted = is_on.then(|| ON.to_owned());
            // The window may be closing.
            let _ = this.update(cx, |this, cx| this.change(field.clone(), wanted, cx));
        };
        let different =
            (now == Value::Different).then(|| div().text_color(colors(cx).muted).child(t("properties.different")));
        let switch = div().debug_selector(move || label.into()).child(switch(label, is_on(&now), change, cx));
        Some(line(label, cx).child(switch).children(different))
    }

    /// Whether Windows holds the files back because they came from the internet. Off takes the mark away with Save.
    fn blocked(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        const LABEL: &str = "properties.blocked";
        let facts = self.facts.as_ref()?;
        let mark = self.before(&Field::Origin)?;
        // A mark can also say that the place is trusted.
        let is_blocked = facts
            .origin
            .as_ref()
            .map_or(*mark == Value::Different || mark.text().is_some(), |origin| origin.is_blocked);
        let this = cx.weak_entity();
        let change = move |is_on: bool, _: &mut gpui::Window, cx: &mut gpui::App| {
            // The window may be closing.
            let _ = this.update(cx, |this, cx| {
                if is_on { this.leave_as_it_was(&Field::Origin, cx) } else { this.change(Field::Origin, None, cx) }
            });
        };
        is_blocked.then(|| {
            let switch = switch(LABEL, !self.changes.contains_key(&Field::Origin), change, cx);
            line(LABEL, cx).child(div().debug_selector(|| LABEL.into()).child(switch))
        })
    }

    /// Only when there is something to change inside.
    pub(super) fn inside_switch(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let has_folder = self.facts.as_ref().is_some_and(|facts| facts.folders > 0);
        let is_mark = MARKS.iter().any(|(field, _)| self.changes.contains_key(field));
        let this = cx.weak_entity();
        let change = move |is_on: bool, _: &mut gpui::Window, cx: &mut gpui::App| {
            let _ = this.update(cx, |this, cx| {
                this.inside = is_on;
                cx.notify();
            });
        };
        (has_folder && is_mark).then(|| {
            let label = "properties.inside";
            line(label, cx).child(div().debug_selector(move || label.into()).child(switch(
                label,
                self.inside,
                change,
                cx,
            )))
        })
    }
}

fn facts_of(about: &About, offset: i64) -> Vec<(&'static str, String)> {
    let now = SystemTime::now();
    let dates =
        [("properties.made", about.made), ("properties.changed", about.changed), ("properties.opened", about.opened)];
    let mut lines = Vec::new();
    if !about.is_folder && about.link.is_none() {
        lines.push(("properties.on_disk", size(about.on_disk)));
    }
    lines.extend(dates.into_iter().filter_map(|(label, date)| Some((label, when(date?, now, offset)))));
    lines
}
