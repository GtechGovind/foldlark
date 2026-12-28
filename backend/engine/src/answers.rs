//! Answers a search again and again while more becomes known.

use std::{cmp::Reverse, time::Duration};

use backend_core::search::Words;

use crate::{
    Cancel, names,
    search::{Answer, Found, LIMIT, Scope, Send, State},
    session::Session,
    unignored::Unignored,
};

/// While drives are being read, new names are looked for this often.
const LOOK_AGAIN: Duration = Duration::from_secs(1);
/// The same before the first names are there, which takes a moment when the saved ones are loaded.
const LOOK_SOON: Duration = Duration::from_millis(50);

pub(crate) fn from_index(
    session: &Session,
    words: &Words,
    scope: &Scope,
    unignored: &mut Unignored,
    events: Send,
    cancel: &Cancel,
) {
    let Ok(stop) = cancel.signal() else { return };
    let mut looks_again = true;
    loop {
        // Asked before the search, so the last answer has every name.
        let reading = session.is_reading();
        // While nobody searches, the index lets changes wait. It catches up now, and then a second look finds them.
        let is_behind = looks_again && !reading && session.index.is_behind();
        looks_again &= !is_behind;
        let has_names = session.index.status().iter().any(|drive| drive.online);
        let answer = match names::in_index(session, words, scope, LIMIT, unignored, cancel) {
            Ok(Some(results)) => Answer::complete(results),
            Ok(None) => return,
            Err(code) => {
                events.send(Err(code));
                return;
            }
        };
        let state = if reading { State::ReadingDrives } else { State::Complete };
        let answer = Answer { state, ..answer };
        if !events.send(Ok(answer))
            || !(reading || is_behind)
            || stop.wait(if has_names { LOOK_AGAIN } else { LOOK_SOON })
        {
            return;
        }
    }
}

/// Reads the folders themselves: with the index off, and on drives it does not cover.
pub(crate) fn from_folders(words: &Words, scope: &Scope, unignored: &mut Unignored, events: Send, cancel: &Cancel) {
    let stopped = || cancel.is_stopped();
    let mut answer = Answer { found: Vec::new(), total: 0, state: State::ReadingFolders, inside: None };
    let mut add = |batch: Vec<Found>| {
        answer.total += batch.len();
        answer.found.extend(batch);
        answer.found.sort_unstable_by_key(|found| Reverse(found.rank));
        answer.found.truncate(LIMIT);
        // When nobody listens any more, `cancel` is set as well.
        events.send(Ok(answer.clone()));
    };
    let result = names::in_folders(words, scope, unignored, &stopped, &mut add);
    if !stopped() {
        answer.state = State::Complete;
        events.send(result.map(|()| answer));
    }
}
