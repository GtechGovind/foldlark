//! How files differ from the last commit of the Git repository around them.
//!
//! It reads Git's own files and never starts a program, so nothing in a strange repository can run. It writes
//! nothing either.

mod ignored;
mod rules;
mod state;
mod status;
mod store;

use plugin_api::git::{Answer, Part, Question};

/// Answers one question of the app. `send` gives false, and `stopped` true, when nobody wants the rest.
pub fn answer(
    question: Question,
    send: &dyn Fn(Part) -> bool,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<Answer, &'static str> {
    match question {
        Question::Status { folder } => status::status(&folder, send, stopped),
        Question::Ignored { paths } => ignored::ignored(&paths, send, stopped).map(Answer::Ignored),
    }
}
