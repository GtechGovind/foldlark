//! Looks into archives, unpacks, makes, changes and tests them.
//!
//! The work is done by the part of Windows that knows archives. This program makes it safe: names are checked,
//! nothing is replaced, and what is suspicious is refused. It runs apart from the app, because a hostile file
//! may crash it.

mod change;
mod error;
mod guard;
mod library;
mod list;
mod mark;
mod names;
mod pack;
mod parts;
mod reader;
mod talk;
mod text;
mod unpack;
mod writer;

use plugin_api::archives::{Done, Part, Question};

use talk::Talk;
use unpack::Wanted;

/// Bytes moved in one step.
const BUFFER: usize = 256 << 10;

/// Answers one question. `send` gets the parts, and says false when nobody wants the rest.
pub fn answer(question: Question, send: &dyn Fn(Part) -> bool) -> Result<Done, &'static str> {
    let talk = Talk::new(send);
    match question {
        Question::List { archive } => list::list(&archive, &talk),
        Question::Unpack { archive, only, inside, to, password, allow_large } => {
            unpack::unpack(&archive, &Wanted::new(only, inside), &to, password.as_ref(), allow_large, &talk)
        }
        Question::Test { archive, password } => list::test(&archive, password.as_ref(), &talk),
        Question::Pack { items, to, how } => pack::pack(&items, &to, &how, &talk),
        Question::Change { archive, to, changes, password } => {
            change::change(&archive, &to, &changes, password.as_ref(), &talk)
        }
    }
}
