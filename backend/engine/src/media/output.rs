//! Where the sound goes, and what time it is for a playing file. The speaker says the time, because it does not run
//! exactly like the clock of the PC. Without a speaker the clock of the PC has to do.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use backend_system::media::Speaker;
use plugin_api::viewer::SOUND_RATE;

const RATE: f64 = SOUND_RATE as f64;
/// How often to look whether Windows plays on another device now.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// One moment of sound, left and right.
pub type Frame = [f32; 2];

pub struct Output {
    /// Only a file with sound has one, and only when the PC does.
    speaker: Option<Speaker>,
    wants_speaker: bool,
    looked: Option<Instant>,
    /// The second at which the speaker, or the clock, began to count.
    start: f64,
    /// Since when it runs, without a speaker. `None` while it is paused.
    since: Option<Instant>,
    is_running: bool,
    /// The second up to which sound was given away.
    pub written: f64,
}

impl Output {
    pub fn new(has_sound: bool) -> Self {
        Self {
            speaker: None,
            wants_speaker: has_sound,
            looked: None,
            start: 0.,
            since: None,
            is_running: false,
            written: 0.,
        }
    }

    /// The second that is heard and seen now.
    pub fn now(&self) -> f64 {
        let gone = match (&self.speaker, self.since) {
            (Some(speaker), _) => speaker.heard().unwrap_or(0.),
            (None, Some(since)) => since.elapsed().as_secs_f64(),
            (None, None) => 0.,
        };
        self.start + gone
    }

    /// Goes to another second, silently.
    pub fn go_to(&mut self, second: f64) {
        self.speaker = None;
        self.begin(second);
    }

    pub fn run(&mut self) {
        if !self.is_running {
            self.is_running = true;
            self.since = Some(Instant::now());
            // The device may have changed meanwhile.
            self.looked = None;
            if let Some(speaker) = &self.speaker
                && speaker.start().is_err()
            {
                self.go_to(self.written);
            }
        }
    }

    pub fn pause(&mut self) {
        self.is_running = false;
        match &self.speaker {
            Some(speaker) => {
                if speaker.stop().is_err() {
                    self.go_to(self.written);
                }
            }
            None => {
                self.start = self.now();
                self.since = None;
            }
        }
    }

    fn begin(&mut self, second: f64) {
        (self.start, self.written) = (second, second);
        self.since = self.is_running.then(Instant::now);
    }

    /// Takes from `sound` what has room now. When it is empty, silence goes on until `silent_to`.
    pub fn write(&mut self, sound: &mut VecDeque<Frame>, volume: f32, silent_to: f64) {
        self.follow_device();
        let Some(speaker) = &self.speaker else {
            // Nobody hears it, but it is over at the same time.
            let gone = (((self.now() - self.written) * RATE).max(0.) as usize).min(sound.len());
            sound.drain(..gone);
            self.written += gone as f64 / RATE;
            return;
        };
        let Ok(room) = speaker.room() else { return self.lose_speaker() };
        let count = room.min(sound.len());
        // Ears hear steps in loudness this way.
        let volume = volume * volume;
        let mut frames: Vec<Frame> =
            sound.drain(..count).map(|[left, right]| [left * volume, right * volume]).collect();
        if sound.is_empty() {
            let end = self.written + frames.len() as f64 / RATE;
            let silent = ((silent_to - end) * RATE).max(0.) as usize;
            frames.resize(frames.len() + silent.min(room - count), [0.; 2]);
        }
        if speaker.write(&frames).is_err() {
            return self.lose_speaker();
        }
        self.written += frames.len() as f64 / RATE;
    }

    /// Somebody unplugged it. The sound goes on at the next one.
    fn lose_speaker(&mut self) {
        self.looked = None;
        self.go_to(self.written);
    }

    fn follow_device(&mut self) {
        if !self.wants_speaker || self.looked.is_some_and(|looked| looked.elapsed() < LOOK_EVERY) {
            return;
        }
        self.looked = Some(Instant::now());
        if self.speaker.as_ref().is_some_and(Speaker::is_current) {
            return;
        }
        let new = Speaker::open(SOUND_RATE).ok().filter(|speaker| speaker.start().is_ok());
        if self.speaker.is_some() || new.is_some() {
            // What the old one still holds is not heard, a fifth of a second at most.
            let second = if self.speaker.is_some() { self.written } else { self.now() };
            self.speaker = new;
            let written = self.written.max(second);
            self.begin(second);
            self.written = written;
        }
    }
}
