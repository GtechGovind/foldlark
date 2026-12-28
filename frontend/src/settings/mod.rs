//! The Settings page and the list of shortcuts. A change shows at once and is saved behind it.

mod add_ons;
mod controls;
mod draw;
mod explore;
mod extensions;
mod files;
mod first_run;
mod help;
mod home;
mod index;
mod keys;
mod look;
mod network;
mod never;
mod options;
mod preview;
mod repair;
mod sample;
mod search;
mod summon;
mod takeover;
mod text_index;
mod updates;
mod windows;
mod work;

use std::collections::HashMap;

use backend_core::settings::Settings;
use gpui::{AppContext, Context, Entity, Subscription, Task, Window};
use gpui_component::{
    input::{InputEvent, InputState},
    slider::{SliderEvent, SliderState, SliderValue, ValueMapping},
};

use self::{
    index::IndexPage,
    network::ConnectionList,
    never::NeverList,
    options::{Control, Page, Range},
    takeover::MainApp,
};
use crate::{
    app::{self, Backend, Run},
    ui::{motion, text::t, theme},
};

pub use first_run::show_first_run;
pub use help::show_help;
pub use repair::check_takeover;

/// In the order of the list at the left.
static PAGES: [&Page; 10] = [
    &look::PAGE,
    &files::PAGE,
    &home::PAGE,
    &search::PAGE,
    &work::PAGE,
    &keys::PAGE,
    &preview::PAGE,
    &network::PAGE,
    &extensions::PAGE,
    &windows::PAGE,
];

pub struct SettingsView {
    run: Run,
    /// The number of the page in [`PAGES`].
    page: usize,
    /// What the user looks for, in small letters. Empty shows the page.
    wanted: String,
    find: Entity<InputState>,
    /// What the page shows. While a slider moves this is ahead of the saved settings.
    now: Settings,
    /// The saved settings as we saw them last.
    saved: Settings,
    /// By the label of their setting.
    sliders: HashMap<&'static str, (Entity<SliderState>, &'static Range)>,
    index: IndexPage,
    never: NeverList,
    main_app: MainApp,
    connections: ConnectionList,
    /// Checks, installs or removes an add-on.
    extension_work: Option<Task<()>>,
    /// The user pressed "Reset" and is asked once more.
    asks_reset: bool,
    room: draw::Room,
    _subscriptions: Vec<Subscription>,
}

impl SettingsView {
    pub fn new(run: Run, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let now = Backend::engine(cx).settings.read(Settings::clone);
        let find = cx.new(|cx| InputState::new(window, cx).placeholder(t("settings.find")));
        let mut subscriptions = vec![
            cx.subscribe_in(&find, window, |view, input, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    view.wanted = input.read(cx).value().trim().to_lowercase();
                    cx.notify();
                }
            }),
            // Set again after every change of the settings, also one by hand in the file.
            cx.observe_global_in::<theme::Sizes>(window, Self::follow_saved),
        ];
        let mut sliders = HashMap::new();
        for setting in PAGES.iter().flat_map(|page| page.columns).flatten().flat_map(|group| group.rows) {
            let Control::Slider(range) = &setting.control else { continue };
            let slider = cx.new(|_| range.slider((range.read)(&now)));
            subscriptions.push(cx.subscribe(&slider, |view, _, event: &SliderEvent, cx| view.slide(range, event, cx)));
            sliders.insert(setting.label, (slider, range));
        }
        Self {
            run,
            page: 0,
            wanted: String::new(),
            find,
            saved: now.clone(),
            now,
            sliders,
            index: IndexPage::default(),
            never: NeverList::default(),
            main_app: MainApp::default(),
            connections: ConnectionList::default(),
            extension_work: None,
            asks_reset: false,
            room: draw::Room::of(window.viewport_size().width),
            _subscriptions: subscriptions,
        }
    }

    /// Opens a page and asks for what only this page shows.
    fn go(&mut self, page: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        self.asks_reset = false;
        if !self.wanted.is_empty() {
            self.wanted.clear();
            self.find.update(cx, |find, cx| find.set_value("", window, cx));
        }
        self.load_parts(cx);
        cx.notify();
    }

    fn load_parts(&mut self, cx: &mut Context<Self>) {
        match PAGES[self.page].title {
            "settings.files" => self.read_add_ons(cx),
            "settings.home" => self.read_never(cx),
            "settings.search" => self.open_index(cx),
            "settings.network" => self.read_connections(cx),
            "settings.windows" => self.read_main_app(cx),
            _ => {}
        }
    }

    /// Shows a change now and saves it behind the window's back.
    fn change(&mut self, change: impl Fn(&mut Settings) + Send + 'static, cx: &mut Context<Self>) {
        let started = self.now.start_with_windows;
        change(&mut self.now);
        self.show_look(cx);
        app::change_settings(change, cx);
        if self.now.start_with_windows != started {
            self.start_with_windows(self.now.start_with_windows, cx);
        }
    }

    /// While the slider moves, only what is on the screen changes. The file is written once, at the end.
    fn slide(&mut self, range: &'static Range, event: &SliderEvent, cx: &mut Context<Self>) {
        let value = |value: &SliderValue| value.end().round() as u16;
        match event {
            SliderEvent::Change(to) => {
                let to = value(to);
                (range.write)(&mut self.now, to);
                Backend::engine(cx).settings.try_out(|settings| (range.write)(settings, to));
                self.show_look(cx);
            }
            SliderEvent::Release(to) => {
                let to = value(to);
                self.change(move |settings| (range.write)(settings, to), cx);
            }
        }
    }

    fn show_look(&self, cx: &mut Context<Self>) {
        motion::set(&self.now, cx);
        theme::apply(&self.now, cx);
        cx.notify();
    }

    /// Takes over what was saved, here, in another window or by hand.
    fn follow_saved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = Backend::engine(cx).settings;
        if settings.read(|settings| *settings == self.saved) {
            return;
        }
        let new = settings.read(Settings::clone);
        let indexes =
            |now: &Settings| (now.index, now.index_skips.clone(), now.text_index, now.text_index_folders.clone());
        if indexes(&new) != indexes(&self.saved) {
            self.read_index(cx);
        }
        self.saved = new.clone();
        self.now = new;
        for (slider, range) in self.sliders.values() {
            let value = f32::from((range.read)(&self.now));
            if slider.read(cx).value().end() != value {
                slider.update(cx, |slider, cx| slider.set_value(value, window, cx));
            }
        }
        cx.notify();
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.asks_reset = false;
        self.change(
            |settings| {
                // Fields that this version does not know belong to another one, and servers and add-ons are no setting.
                let (other, servers) = (std::mem::take(&mut settings.other), std::mem::take(&mut settings.servers));
                let extensions = std::mem::take(&mut settings.extensions);
                let welcomed = settings.welcomed;
                *settings = Settings { other, servers, extensions, welcomed, ..Settings::default() };
            },
            cx,
        );
    }
}

impl Range {
    fn slider(&self, value: u16) -> SliderState {
        let state = SliderState::new().min(self.least.into()).max(self.most.into()).step(self.step.into());
        let state = if self.is_doubling { state.mapping(ValueMapping::Logarithmic) } else { state };
        state.default_value(f32::from(value))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/settings.rs"]
mod tests;
