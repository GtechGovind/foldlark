//! What keys do in the open menu, and where the arrow keys lead. Greyed-out rows are skipped.

use gpui::{Context, KeyDownEvent, Window};

use super::{draw::name, layer::MenuLayer, place, rows::Menu};

/// The next row down, or up. The tiles count as one row. After the last comes the first.
pub fn vertical(menu: &Menu, now: Option<usize>, is_down: bool) -> Option<usize> {
    let tiles = menu.tiles.len();
    let tile = now.filter(|at| *at < tiles).or_else(|| free(menu).next().filter(|at| *at < tiles));
    let rows = free(menu).filter(|at| *at >= tiles);
    let stops: Vec<usize> = tile.into_iter().chain(rows).collect();
    let last = stops.len().checked_sub(1)?;
    let next = match now.and_then(|now| stops.iter().position(|at| *at == now)) {
        // The rows are what the eye is on. The tiles are one step up from there.
        None if is_down => usize::from(tile.is_some()).min(last),
        None => last,
        Some(at) if is_down => (at + 1) % stops.len(),
        Some(at) => at.checked_sub(1).unwrap_or(last),
    };
    stops.get(next).copied()
}

/// The next tile to the side. `None` when `now` is not a tile.
pub fn sideways(menu: &Menu, now: Option<usize>, is_right: bool) -> Option<usize> {
    let tiles: Vec<usize> = free(menu).take_while(|at| *at < menu.tiles.len()).collect();
    let at = tiles.iter().position(|at| Some(*at) == now)?;
    let step = if is_right { 1 } else { tiles.len() - 1 };
    tiles.get((at + step) % tiles.len()).copied()
}

pub fn first(menu: &Menu) -> Option<usize> {
    free(menu).next()
}

pub fn last(menu: &Menu) -> Option<usize> {
    free(menu).last()
}

/// The next row whose name starts with this letter. After the last comes the first.
pub fn by_letter(menu: &Menu, now: Option<usize>, letter: &str) -> Option<usize> {
    let starts = |at: &usize| menu.row(*at).is_some_and(|row| name(row).to_lowercase().starts_with(letter));
    let fits: Vec<usize> = free(menu).filter(starts).collect();
    fits.iter().find(|at| now.is_none_or(|now| **at > now)).or(fits.first()).copied()
}

fn free(menu: &Menu) -> impl Iterator<Item = usize> {
    menu.all().enumerate().filter(|(_, row)| row.blocked.is_none()).map(|(at, _)| at)
}

impl MenuLayer {
    /// All keys belong to the open menu.
    pub(super) fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let Some(open) = &mut self.open else { return };
        open.crossing = None;
        // Rows are scrolled to while they are drawn. The signs at the edges know it one frame later.
        cx.on_next_frame(window, |_, _, cx| cx.notify());
        let key = match event.keystroke.key.as_str() {
            "tab" if event.keystroke.modifiers.shift => "up",
            "tab" => "down",
            key => key,
        };
        let is_beside = open.beside.as_ref().is_some_and(|beside| beside.has_keyboard);
        let at = match &open.beside {
            Some(beside) if is_beside => beside.at,
            _ => open.at,
        };
        let Some(menu) = (if is_beside { open.menu_beside() } else { Some(&open.menu) }) else { return };
        let modifiers = event.keystroke.modifiers;
        let has_command = modifiers.control || modifiers.alt || modifiers.platform;
        let next = match key {
            "up" | "down" => vertical(menu, at, key == "down"),
            "home" => first(menu),
            "end" => last(menu),
            "left" | "right" => sideways(menu, at, key == "right"),
            letter if letter.chars().count() == 1 && !has_command => by_letter(menu, at, &letter.to_lowercase()),
            _ => None,
        };
        let is_folded = |at: &usize| menu.row(*at).is_some_and(|row| row.sub.is_some()) && !menu.is_unfolded(*at);
        let folded = at.filter(|at| is_beside && is_folded(at));
        if let Some(next) = next {
            return self.go(is_beside, next, cx);
        }
        match key {
            "left" | "escape" if is_beside => open.beside = None,
            "escape" => self.close(window, cx),
            "right" | "enter" | "space" if !is_beside && open.go_beside() => {}
            "right" if let Some(at) = folded => open.toggle(at),
            "enter" | "space" => {
                if let Some(at) = at {
                    self.choose(is_beside, at, window, cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// Lights a row and scrolls to it.
    fn go(&mut self, is_beside: bool, at: usize, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else { return };
        match &mut open.beside {
            Some(beside) if is_beside => beside.at = Some(at),
            _ => (open.at, open.beside) = (Some(at), None),
        }
        let menu = if is_beside { open.menu_beside() } else { Some(&open.menu) };
        let scroll = open.beside.as_ref().filter(|_| is_beside).map_or(&open.scroll, |beside| &beside.scroll);
        if let Some(menu) = menu {
            scroll.scroll_to_item(place::row_top(menu, at).1);
        }
        cx.notify();
    }
}
