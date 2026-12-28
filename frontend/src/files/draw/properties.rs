//! Columns with details that Windows reads from files, such as an artist. Only for the rows on screen.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    rc::Rc,
    time::{Duration, SystemTime},
};

use backend_core::settings::ColumnId;
use backend_engine::inspect::Property;
use gpui::{App, Context, Global, SharedString, Subscription, Task};

use crate::{
    app::Backend,
    files::{FolderView, draw::pictures::picture_key},
};

/// Scrolling asks at most this often.
const WAIT: Duration = Duration::from_millis(80);

/// Which file it is, and the size and date it had. Names repeat in the folders inside, so it is not the name.
type Stamp = (u64, u64, Option<SystemTime>);

#[derive(Default)]
pub struct Details {
    /// The details that are read, by Windows' own names.
    names: Vec<String>,
    /// In the order of `names`.
    known: HashMap<Stamp, Vec<SharedString>>,
    /// What was asked for last. It is not asked for again, also when Windows gave no answer.
    asked: HashSet<Stamp>,
    /// Dropping it stops the work.
    reader: Option<Task<()>>,
}

/// What Windows calls its details, in the user's language. Read once, when the first one is shown.
#[derive(Default)]
struct Names {
    all: Rc<[Property]>,
    reader: Option<Task<()>>,
}

impl Global for Names {}

/// Every detail there is. Empty until Windows has answered.
pub fn all(cx: &mut App) -> Rc<[Property]> {
    read_names(cx);
    cx.try_global::<Names>().map(|names| names.all.clone()).unwrap_or_default()
}

/// Calls `then` when the answer of Windows is there.
pub fn when_named<T: 'static>(cx: &mut Context<T>, then: fn(&mut T, &mut Context<T>)) -> Subscription {
    cx.observe_global::<Names>(then)
}

/// What Windows calls a detail, or the end of its own name for it until that is known.
pub(super) fn label(name: &str, cx: &App) -> SharedString {
    let known = cx.try_global::<Names>().and_then(|names| names.all.iter().find(|property| property.name == name));
    let short = || name.rsplit('.').next().unwrap_or(name);
    SharedString::new(known.map_or_else(short, |property| &property.label))
}

fn read_names(cx: &mut App) {
    if cx.try_global::<Names>().is_some_and(|names| !names.all.is_empty() || names.reader.is_some()) {
        return;
    }
    // Without a thread, the next look asks again.
    let Ok(reading) = Backend::engine(cx).inspect.properties() else { return };
    let reader = cx.spawn(async move |cx| {
        let all = reading.next().await.and_then(Result::ok).unwrap_or_default();
        cx.update(|cx| {
            cx.global_mut::<Names>().all = all.into();
            cx.refresh_windows();
        });
    });
    cx.set_global(Names { reader: Some(reader), ..Names::default() });
}

impl Details {
    /// Another folder has other files.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

impl FolderView {
    /// Call it with the rows of every frame.
    pub(in crate::files) fn read_properties(&mut self, on_screen: Range<usize>, cx: &mut Context<Self>) {
        let names = self.columns_shown().filter_map(|(id, _)| match id {
            ColumnId::Property(name) => Some(name),
            _ => None,
        });
        if !names.eq(&self.details.names) {
            let names = self.columns_shown().filter_map(|(id, _)| match id {
                ColumnId::Property(name) => Some(name.clone()),
                _ => None,
            });
            self.details = Details { names: names.collect(), ..Details::default() };
        }
        if self.details.names.is_empty() {
            return;
        }
        let on_screen = self.rows.visible.get(on_screen).unwrap_or_default();
        let missing = on_screen.iter().copied().filter(|&at| {
            // Reading a file that is only in the cloud would download it.
            !self.rows.items[at].cloud_only && self.known_properties(at).is_none()
        });
        let missing: Vec<usize> = missing.collect();
        if missing.iter().all(|&at| self.details.asked.contains(&self.stamp(at))) {
            return;
        }
        let files: Vec<_> = missing.iter().filter_map(|at| Some((*at, self.path(*at)?))).collect();
        // The items can move while the files are read.
        let read: HashMap<usize, Stamp> = missing.iter().map(|&at| (at, self.stamp(at))).collect();
        self.details.asked = read.values().copied().collect();
        let (inspect, names) = (Backend::engine(cx).inspect, self.details.names.clone());
        self.details.reader = Some(cx.spawn(async move |this, cx| {
            cx.update(read_names);
            cx.background_executor().timer(WAIT).await;
            // Without a thread the columns stay empty until the next scroll.
            let working = inspect.details(files, names).ok();
            while let Some((at, texts)) = async { working.as_ref()?.next().await }.await {
                let Some(&stamp) = read.get(&at) else { continue };
                let kept = this.update(cx, |this, cx| {
                    let texts = texts.into_iter().map(SharedString::from).collect();
                    this.details.known.insert(stamp, texts);
                    cx.notify();
                });
                // The pane is closed.
                if kept.is_err() {
                    return;
                }
            }
        }));
    }

    fn stamp(&self, at: usize) -> Stamp {
        let item = &self.rows.items[at];
        (picture_key(&self.rows, at), item.size, item.modified)
    }

    fn known_properties(&self, at: usize) -> Option<&[SharedString]> {
        self.details.known.get(&self.stamp(at)).map(Vec::as_slice)
    }

    /// What Windows says about an item, once it was read.
    pub(super) fn property(&self, at: usize, name: &str) -> Option<SharedString> {
        let column = self.details.names.iter().position(|other| other == name)?;
        self.known_properties(at)?.get(column).cloned()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/files/draw/properties.rs"]
mod tests;
