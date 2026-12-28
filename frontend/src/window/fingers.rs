//! What the fingers in the window mean. One finger goes to the window library, which knows a tap, a long press and
//! gliding on. It does not know two fingers, so what they do is found out here.

use backend_engine::touch::Does;
use gpui::{
    Modifiers, Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, ScrollSource, TouchEvent, TouchId, TouchPhase,
    point, px,
};

use crate::ui::touch::zoom_to_scroll;

/// Fingers never lie quite still, so this much decides what two of them do.
const DECIDES: f32 = 10.;

#[derive(Default)]
pub struct Fingers {
    down: Vec<Down>,
    /// The library wants a number of its own for every touch.
    touches: u64,
    /// From the second finger on, until all are gone.
    pair: Option<Pair>,
}

struct Down {
    finger: u32,
    touch: TouchId,
    at: Point<Pixels>,
}

struct Pair {
    fingers: [u32; 2],
    does: Two,
    /// How far apart they were, and where the middle between them was, when it was last told.
    apart: f32,
    middle: Point<Pixels>,
    start: Point<Pixels>,
}

#[derive(Clone, Copy, PartialEq)]
enum Two {
    Undecided,
    Zoom,
    Move,
    /// One was lifted. The other one does nothing more.
    Over,
}

impl Fingers {
    pub fn is_empty(&self) -> bool {
        self.down.is_empty()
    }

    /// What the window has to hear now that a finger did this.
    pub fn hear(&mut self, finger: u32, does: Does, at: Point<Pixels>) -> Option<PlatformInput> {
        let known = self.down.iter().position(|down| down.finger == finger);
        match (does, known) {
            (Does::Touch, None) => self.touched(finger, at),
            (Does::Move, Some(known)) => {
                self.down[known].at = at;
                if self.pair.is_some() {
                    return self.pair_moved();
                }
                Some(one(self.down[known].touch, TouchPhase::Moved, at))
            }
            (Does::Lift | Does::Lose, Some(known)) => {
                let phase = if does == Does::Lift { TouchPhase::Ended } else { TouchPhase::Cancelled };
                self.gone(known, phase, at)
            }
            // One that touched outside, or before we listened.
            _ => None,
        }
    }

    fn touched(&mut self, finger: u32, at: Point<Pixels>) -> Option<PlatformInput> {
        self.touches += 1;
        let touch = TouchId(self.touches);
        self.down.push(Down { finger, touch, at });
        match &self.down[..] {
            [_] => Some(one(touch, TouchPhase::Started, at)),
            [first, _] if self.pair.is_none() => {
                let (apart, middle) = between(first.at, at);
                let fingers = [first.finger, finger];
                self.pair = Some(Pair { fingers, does: Two::Undecided, apart, middle, start: middle });
                // Whatever the first one began, it was not meant.
                Some(one(first.touch, TouchPhase::Cancelled, first.at))
            }
            _ => None,
        }
    }

    fn pair_moved(&mut self) -> Option<PlatformInput> {
        let place = |finger| self.down.iter().find(|down| down.finger == finger).map(|down| down.at);
        let pair = self.pair.as_mut()?;
        let (apart, middle) = between(place(pair.fingers[0])?, place(pair.fingers[1])?);
        let moved = middle - pair.middle;
        let mut phase = TouchPhase::Moved;
        if pair.does == Two::Undecided {
            let (wider, farther) = ((apart - pair.apart).abs(), length(moved));
            if wider.max(farther) < DECIDES {
                return None;
            }
            pair.does = if wider > farther { Two::Zoom } else { Two::Move };
            phase = TouchPhase::Started;
        }
        let times = apart / pair.apart;
        let told = match pair.does {
            Two::Zoom => pair.scroll(point(px(0.), px(zoom_to_scroll(times))), phase),
            Two::Move => pair.scroll(moved, phase),
            Two::Undecided | Two::Over => return None,
        };
        (pair.apart, pair.middle) = (apart, middle);
        Some(told)
    }

    fn gone(&mut self, known: usize, phase: TouchPhase, at: Point<Pixels>) -> Option<PlatformInput> {
        let gone = self.down.remove(known);
        let Some(pair) = &mut self.pair else { return Some(one(gone.touch, phase, at)) };
        let ended = (pair.fingers.contains(&gone.finger) && matches!(pair.does, Two::Zoom | Two::Move))
            .then(|| pair.scroll(Point::default(), phase));
        if pair.fingers.contains(&gone.finger) {
            pair.does = Two::Over;
        }
        if self.down.is_empty() {
            self.pair = None;
        }
        ended
    }
}

impl Pair {
    /// Zooming is what Ctrl and the wheel do. Moving is for the sheets, wherever the fingers are, as with Alt.
    fn scroll(&self, by: Point<Pixels>, touch_phase: TouchPhase) -> PlatformInput {
        let is_zoom = self.does == Two::Zoom;
        PlatformInput::Scroll(ScrollEvent {
            position: self.start,
            delta: ScrollDelta::Pixels(by),
            modifiers: Modifiers { control: is_zoom, alt: !is_zoom, ..Modifiers::default() },
            touch_phase,
            source: ScrollSource::Touch,
        })
    }
}

fn one(id: TouchId, phase: TouchPhase, position: Point<Pixels>) -> PlatformInput {
    PlatformInput::Touch(TouchEvent { id, phase, position, predicted_position: None, force: None })
}

/// How far two places are from each other, never quite nothing, and the middle between them.
fn between(one: Point<Pixels>, other: Point<Pixels>) -> (f32, Point<Pixels>) {
    (length(other - one).max(1.), point((one.x + other.x) / 2., (one.y + other.y) / 2.))
}

fn length(way: Point<Pixels>) -> f32 {
    f32::from(way.x).hypot(f32::from(way.y))
}

#[cfg(test)]
#[path = "../../tests/unit/window/fingers.rs"]
mod tests;
