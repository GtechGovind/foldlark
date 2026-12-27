//! The points behind the ranking, and the days they are counted in.
//! The table in `mod.rs` explains them.

use std::{
    path::Path,
    time::{Duration, SystemTime},
};

use super::Reason;

const EDITED: f64 = 4.0;
const OPENED: f64 = 3.0;
const WITH_PROJECT: f64 = 4.0;
const EACH_COUNTED: f64 = 0.3;
const MOST_COUNTED: u32 = 10;
const IN_PINNED_FOLDER: f64 = 0.5;

/// Points from one use fall to half after this many days.
const HALF_AFTER_DAYS: f64 = 3.0;
/// Opened on fewer days than this is not "often".
const OFTEN_DAYS: u32 = 3;
/// Days we count and name one by one. They fit in the bits of a `u32`.
const COUNTED_DAYS: u32 = 30;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Clocks are corrected by seconds all the time. That is not a time in the future.
const CLOCK_SLACK: Duration = Duration::from_secs(5 * 60);

/// A day in words that stay true, counted in the user's own days.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Today,
    Yesterday,
    /// 2 to 29 days ago.
    DaysAgo(u32),
    /// 30 or more days ago, or the clock was wrong and the day is not known.
    Earlier,
}

/// Turns times into days before now.
pub(super) struct Clock {
    now: SystemTime,
    today_started: SystemTime,
}

/// One use, seen from now.
#[derive(Clone, Copy)]
pub(super) struct Moment {
    time: SystemTime,
    /// Exact days since then, for fading.
    age: f64,
    /// Midnights since then: 0 is today. `None` when older than we count, or unknown.
    day: Option<u32>,
}

impl Clock {
    pub(super) fn new(now: SystemTime, today_started: SystemTime) -> Self {
        Self { now, today_started: today_started.min(now) }
    }

    pub(super) fn moment(&self, time: SystemTime) -> Moment {
        let age = match self.now.duration_since(time) {
            Ok(age) => age.as_secs_f64() / DAY.as_secs_f64(),
            Err(ahead) if ahead.duration() <= CLOCK_SLACK => 0.0,
            // The clock was wrong then or is wrong now. The use is real but its day is
            // not known, so it counts as old and can never hold the first place.
            Err(_) => return Moment { time, age: f64::from(COUNTED_DAYS), day: None },
        };
        // One hour is off by a day after the clocks change. We accept that twice a year.
        let midnights = match self.today_started.duration_since(time) {
            Ok(before) => before.as_nanos().div_ceil(DAY.as_nanos()),
            Err(_) => 0,
        };
        let day = u32::try_from(midnights).ok().filter(|day| *day < COUNTED_DAYS);
        Moment { time, age, day }
    }
}

impl Moment {
    /// 1 now, a half after 3 days, a third after 6 days, and so on.
    fn freshness(self) -> f64 {
        HALF_AFTER_DAYS / (HALF_AFTER_DAYS + self.age)
    }

    fn when(self) -> When {
        match self.day {
            Some(0) => When::Today,
            Some(1) => When::Yesterday,
            Some(days) => When::DaysAgo(days),
            None => When::Earlier,
        }
    }
}

/// Everything known about one file, folder or app.
pub(super) struct Facts<'a, T: ?Sized> {
    pub(super) what: &'a T,
    /// Only decides between equal points, so a time in the future does no harm.
    pub(super) last_use: Option<SystemTime>,
    pub(super) in_pinned_folder: bool,
    edited: Option<Moment>,
    opened: Option<Moment>,
    with_project: Option<(Moment, &'a Path)>,
    /// One bit for each of the last 30 days, so many opens in one day count once.
    open_days: u32,
    files_inside: u32,
}

impl<'a, T: ?Sized> Facts<'a, T> {
    pub(super) fn new(what: &'a T) -> Self {
        Self {
            what,
            last_use: None,
            in_pinned_folder: false,
            edited: None,
            opened: None,
            with_project: None,
            open_days: 0,
            files_inside: 0,
        }
    }

    pub(super) fn edit(&mut self, at: Moment) {
        self.last_use = self.last_use.max(Some(at.time));
        self.edited = Some(fresher(self.edited, at));
    }

    pub(super) fn open(&mut self, at: Moment) {
        self.last_use = self.last_use.max(Some(at.time));
        self.opened = Some(fresher(self.opened, at));
        self.open_days |= at.day.map_or(0, |day| 1 << day);
    }

    /// Counts a use of an app with a file directly in `folder`, the current project.
    pub(super) fn use_with_project(&mut self, at: Moment, folder: &'a Path) {
        let freshest = fresher(self.with_project.map(|(moment, _)| moment), at);
        self.with_project = Some((freshest, folder));
    }

    pub(super) fn add_file_inside(&mut self, last_use: Option<SystemTime>) {
        self.last_use = self.last_use.max(last_use);
        self.files_inside += 1;
    }

    pub(super) fn used_this_week(&self) -> bool {
        [self.edited, self.opened].into_iter().flatten().any(|at| at.day.is_some_and(|day| day < 7))
    }

    /// All points together, and the fact that gave the most. `None` when never used.
    pub(super) fn score(&self) -> Option<(f64, Reason)> {
        let often = self.open_days.count_ones();
        let counted = |count: u32| EACH_COUNTED * f64::from(count.min(MOST_COUNTED));
        let facts = [
            self.edited.map(|at| (EDITED * at.freshness(), Reason::Edited(at.when()))),
            self.with_project
                .map(|(at, folder)| (WITH_PROJECT * at.freshness(), Reason::UsedWithThisProject(folder.into()))),
            self.opened.map(|at| (OPENED * at.freshness(), Reason::Opened(at.when()))),
            (often >= OFTEN_DAYS).then(|| (counted(often), Reason::OpenedOften(often))),
            (self.files_inside > 0).then(|| (counted(self.files_inside), Reason::FilesUsedInside(self.files_inside))),
            self.in_pinned_folder.then_some((IN_PINNED_FOLDER, Reason::InPinnedFolder)),
        ];
        let mut strongest: Option<(f64, Reason)> = None;
        let mut total = 0.0;
        for (points, reason) in facts.into_iter().flatten() {
            total += points;
            if strongest.as_ref().is_none_or(|(most, _)| points > *most) {
                strongest = Some((points, reason));
            }
        }
        strongest.map(|(_, reason)| (total, reason))
    }
}

/// The use that is closer to now.
fn fresher(old: Option<Moment>, new: Moment) -> Moment {
    old.filter(|old| old.age <= new.age).unwrap_or(new)
}
