//! Plays a sound or a video. Everything happens on one thread, which sleeps while it is paused.

use std::{
    collections::VecDeque,
    io,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    time::Duration,
};

use backend_system::media::SharedMemory;
use plugin_api::viewer::{Answer, Played, SOUND_FRAME, SOUND_RATE, What};

use super::{
    OpenMedia, Picture,
    output::{Frame, Output},
    viewer::{OpenFile, Playable, picture},
};
use crate::{Cancel, Events, Running};

/// What is kept ready, in seconds. The speaker holds some of it.
const SOUND_AHEAD: f64 = 0.4;
const PICTURES_AHEAD: usize = 2;
/// A sound without a picture tells this often where it is.
const TELL_EVERY: f64 = 0.1;
/// Sound is written at least this often. The speaker holds three times as much.
const LONGEST_SLEEP: Duration = Duration::from_millis(60);
/// Longer gaps in a file are rubbish.
const LONGEST_GAP: f64 = 60.;
/// Two parts of a sound that are this close belong together.
const CLOSE: f64 = 0.02;

/// What the player tells the window.
pub enum PlayEvent {
    /// Show this picture. It belongs to this second.
    Picture(f64, Picture),
    /// Where a sound is now.
    At(f64),
    /// Everything was played.
    End,
    /// It cannot go on, with a short fixed reason.
    Problem(&'static str),
}

enum Order {
    Play,
    Pause,
    Seek(f64),
    Volume(f32),
    Size(u32, u32),
}

/// What the window tells the player. Dropping it ends the playing.
pub struct Player(Sender<Order>);

impl Player {
    /// Goes on, or begins again when all was played.
    pub fn play(&self) {
        self.tell(Order::Play);
    }

    /// Nothing is unpacked any more until [`Self::play`] or [`Self::seek`].
    pub fn pause(&self) {
        self.tell(Order::Pause);
    }

    /// Jumps to a second. Shows its picture also while it is paused.
    pub fn seek(&self, seconds: f64) {
        self.tell(Order::Seek(seconds));
    }

    /// From 0 to 1.
    pub fn set_volume(&self, volume: f32) {
        self.tell(Order::Volume(volume));
    }

    /// The most pixels that a picture has room for.
    pub fn set_size(&self, width: u32, height: u32) {
        self.tell(Order::Size(width, height));
    }

    fn tell(&self, order: Order) {
        // An error means that it has ended after a problem, which the window knows.
        let _ = self.0.send(order);
    }
}

/// Starts paused, and sends the first picture.
pub fn start(media: &OpenMedia, size: (u32, u32), volume: f32) -> io::Result<(Player, Running<PlayEvent>)> {
    let (sender, orders) = channel();
    let (file, facts) = (media.file.clone(), media.facts);
    let running = Running::start("player", move |events, cancel| {
        let source = Source { file, facts, size, canvas: None, next: Some(0.), is_end: false };
        let mut playing = Playing {
            source,
            output: Output::new(facts.has_sound),
            volume,
            pictures: VecDeque::new(),
            sound: VecDeque::new(),
            sound_end: 0.,
            is_playing: false,
            told: 0.,
        };
        if let Err(code) = playing.run(&orders, events, cancel)
            && code != "stopped"
        {
            events.send(PlayEvent::Problem(code));
        }
    })?;
    Ok((Player(sender), running))
}

/// Gets the parts of the file from the locked program.
struct Source {
    file: OpenFile,
    facts: Playable,
    size: (u32, u32),
    canvas: Option<SharedMemory>,
    /// Where to go before the next part.
    next: Option<f64>,
    is_end: bool,
}

/// What came at once: a picture, some sound, or both.
struct Part {
    picture: Option<(f64, Picture)>,
    sound: Option<(f64, Vec<Frame>)>,
}

impl Source {
    fn part(&mut self, cancel: &Cancel) -> Result<Part, &'static str> {
        let (width, height) = self.facts.picture.map_or((0, 0), |_| self.size);
        let size = width as usize * height as usize * 4 + SOUND_RATE as usize * SOUND_FRAME;
        if self.canvas.as_ref().is_none_or(|canvas| canvas.size() != size) {
            self.canvas = Some(SharedMemory::new(size).map_err(|_| "windows_error")?);
        }
        let canvas = self.canvas.as_ref().ok_or("windows_error")?;
        let seek = self.next;
        let what = |canvas| What::Play { seek, width, height, canvas };
        let Answer::Played(played) = self.file.ask(what, Some(canvas), &mut |_| (), cancel)? else {
            return Err("damaged");
        };
        (self.next, self.is_end) = (None, played.is_end);
        Part::read(&played, canvas)
    }
}

impl Part {
    fn read(played: &Played, canvas: &SharedMemory) -> Result<Self, &'static str> {
        let is_time = |at: f64| if (-10. ..1e8).contains(&at) { Ok(at) } else { Err("damaged") };
        let picture = match played.picture {
            Some((at, width, height)) => Some((is_time(at)?, picture(canvas, width, height)?)),
            None => None,
        };
        let start = picture.as_ref().map_or(0, |(_, picture)| picture.pixels.len());
        let sound = match played.sound {
            Some((at, bytes)) => {
                let bytes = canvas.read(start, bytes as usize).ok_or("damaged")?;
                let number = |number: f32| if number.is_finite() { number.clamp(-1., 1.) } else { 0. };
                let numbers = bytes.as_chunks().0.iter().map(|bytes| number(f32::from_le_bytes(*bytes)));
                let numbers: Vec<f32> = numbers.collect();
                Some((is_time(at)?, numbers.as_chunks().0.to_vec()))
            }
            None => None,
        };
        Ok(Self { picture, sound })
    }
}

struct Playing {
    source: Source,
    output: Output,
    volume: f32,
    pictures: VecDeque<(f64, Picture)>,
    sound: VecDeque<Frame>,
    /// The second at which the last waiting sound ends.
    sound_end: f64,
    is_playing: bool,
    /// The last second that the window heard of.
    told: f64,
}

impl Playing {
    fn run(
        &mut self,
        orders: &Receiver<Order>,
        events: &Events<PlayEvent>,
        cancel: &Cancel,
    ) -> Result<(), &'static str> {
        loop {
            let is_heard = if self.is_playing { self.go_on(events, cancel)? } else { self.stand(events, cancel)? };
            if !is_heard {
                return Ok(());
            }
            let order = if self.is_playing {
                orders.recv_timeout(self.pause_until_next())
            } else {
                // Costs nothing until the user does something.
                orders.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match order {
                Ok(order) => self.obey(order, orders),
                Err(RecvTimeoutError::Timeout) => {}
                // The window has closed it.
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    }

    /// Carries out what waits. Of many jumps, as when a slider is dragged, only the last one counts.
    fn obey(&mut self, first: Order, orders: &Receiver<Order>) {
        let mut seek = None;
        for order in std::iter::once(first).chain(orders.try_iter()) {
            match order {
                Order::Play => {
                    if self.is_over() && seek.is_none() {
                        seek = Some(0.);
                    }
                    self.is_playing = true;
                    self.output.run();
                }
                Order::Pause => {
                    self.is_playing = false;
                    self.output.pause();
                }
                Order::Seek(second) => seek = Some(second),
                Order::Volume(volume) => self.volume = volume.clamp(0., 1.),
                Order::Size(width, height) => self.source.size = (width, height),
            }
        }
        if let Some(second) = seek {
            let end = self.source.facts.seconds;
            self.go_to(if end > 0. { second.clamp(0., end) } else { second.max(0.) });
        }
    }

    fn go_to(&mut self, second: f64) {
        self.output.go_to(second);
        self.pictures.clear();
        self.sound.clear();
        (self.sound_end, self.told) = (second, second);
        (self.source.next, self.source.is_end) = (Some(second), false);
    }

    /// Paused. Only shows the picture of a new place. False when nobody listens any more.
    fn stand(&mut self, events: &Events<PlayEvent>, cancel: &Cancel) -> Result<bool, &'static str> {
        if self.source.next.is_none() || self.source.facts.picture.is_none() {
            return Ok(true);
        }
        while self.pictures.is_empty() && !self.source.is_end {
            self.fill(cancel)?;
        }
        Ok(self.pictures.pop_front().is_none_or(|(at, picture)| events.send(PlayEvent::Picture(at, picture))))
    }

    /// One small step of playing. False when nobody listens any more.
    fn go_on(&mut self, events: &Events<PlayEvent>, cancel: &Cancel) -> Result<bool, &'static str> {
        if self.wants_more() {
            self.fill(cancel)?;
        }
        // A picture only comes when all sound before it is here. So the sound has ended, or has a gap.
        let silent_to = self.pictures.back().map_or(0., |(at, _)| at + LONGEST_SLEEP.as_secs_f64());
        self.output.write(&mut self.sound, self.volume, silent_to);
        let now = self.output.now();
        // Late ones are left out, so that sound and picture stay together.
        let mut due = None;
        while self.pictures.front().is_some_and(|(at, _)| *at <= now) {
            due = self.pictures.pop_front();
        }
        if let Some((at, picture)) = due {
            self.told = at;
            if !events.send(PlayEvent::Picture(at, picture)) {
                return Ok(false);
            }
        } else if (now - self.told).abs() >= TELL_EVERY {
            self.told = now;
            if !events.send(PlayEvent::At(now)) {
                return Ok(false);
            }
        }
        if self.is_over() {
            self.is_playing = false;
            self.output.pause();
            return Ok(events.send(PlayEvent::End));
        }
        Ok(true)
    }

    fn wants_more(&self) -> bool {
        let facts = &self.source.facts;
        let needs_sound = facts.has_sound && self.sound_end - self.output.now() < SOUND_AHEAD;
        let needs_picture = facts.picture.is_some() && self.pictures.len() < PICTURES_AHEAD;
        // A sound that ended long before the picture must not make the pictures pile up.
        let is_full = self.pictures.back().is_some_and(|(at, _)| at - self.output.now() > SOUND_AHEAD);
        !self.source.is_end && !is_full && (needs_sound || needs_picture)
    }

    /// Whether everything was seen and heard.
    fn is_over(&self) -> bool {
        self.source.is_end
            && self.pictures.is_empty()
            && self.sound.is_empty()
            && self.output.now() >= self.output.written - CLOSE
    }

    fn pause_until_next(&self) -> Duration {
        if self.wants_more() {
            return Duration::ZERO;
        }
        let next = self.pictures.front().map(|(at, _)| (at - self.output.now()).max(0.));
        next.map_or(LONGEST_SLEEP, |next| Duration::from_secs_f64(next).min(LONGEST_SLEEP))
    }

    /// Gets the next part.
    fn fill(&mut self, cancel: &Cancel) -> Result<(), &'static str> {
        let part = match self.source.part(cancel) {
            // The program closed while nobody asked, and does not know any more where it was.
            Err("not_open") => {
                self.go_to(self.output.now());
                self.source.part(cancel)?
            }
            part => part?,
        };
        self.pictures.extend(part.picture);
        if let Some((start, sound)) = part.sound {
            let gap = start - self.sound_end;
            let missing = if gap > CLOSE { gap.min(LONGEST_GAP) } else { 0. };
            self.sound.extend(std::iter::repeat_n([0.; 2], (missing * f64::from(SOUND_RATE)) as usize));
            // After a jump the first part begins a little too early.
            let early = if gap < -CLOSE { (-gap * f64::from(SOUND_RATE)) as usize } else { 0 };
            let kept = &sound[early.min(sound.len())..];
            self.sound.extend(kept);
            self.sound_end += missing + kept.len() as f64 / f64::from(SOUND_RATE);
        }
        Ok(())
    }
}
