//! The pages that lie over the open folder and do one larger job with what is in it.

use gpui::{AnyElement, App, Context, Entity, FocusHandle, IntoElement, Subscription, Window};

use super::{BatchRename, Checksums, OwnCommands, Pictures, RulesPage};

/// A page that lies over the open folder, and belongs to what is selected there. It has no history: it goes when the
/// user leaves the folder. A page that is a place of its own is a `PanePage`.
#[derive(Clone)]
pub enum CoverPage {
    Rename(Entity<BatchRename>),
    Checksums(Entity<Checksums>),
    Pictures(Entity<Pictures>),
    OwnCommands(Entity<OwnCommands>),
    Rules(Entity<RulesPage>),
}

impl CoverPage {
    /// Gives the page the keyboard.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Rename(page) => page.update(cx, |page, cx| page.focus(window, cx)),
            Self::Checksums(page) => page.update(cx, |page, cx| page.focus(window, cx)),
            Self::Pictures(page) => page.update(cx, |page, cx| page.focus(window, cx)),
            Self::OwnCommands(page) => page.update(cx, |page, cx| page.focus(window, cx)),
            Self::Rules(page) => page.update(cx, |page, cx| page.focus(window, cx)),
        }
    }

    pub fn draw(&self) -> AnyElement {
        match self {
            Self::Rename(page) => page.clone().into_any_element(),
            Self::Checksums(page) => page.clone().into_any_element(),
            Self::Pictures(page) => page.clone().into_any_element(),
            Self::OwnCommands(page) => page.clone().into_any_element(),
            Self::Rules(page) => page.clone().into_any_element(),
        }
    }
}

/// Runs `work` when Escape is pressed inside `focus`. A text box would keep that key for itself.
pub fn on_escape<T: 'static>(
    focus: &FocusHandle,
    cx: &mut Context<T>,
    work: fn(&mut T, &mut Window, &mut Context<T>),
) -> Subscription {
    let (page, inside) = (cx.weak_entity(), focus.clone());
    cx.intercept_keystrokes(move |event, window, cx| {
        if event.keystroke.key == "escape" && inside.contains_focused(window, cx) {
            cx.stop_propagation();
            // The page may be closing already.
            let _ = page.update(cx, |page, cx| work(page, window, cx));
        }
    })
}
