//! Answers the app's questions about sharing. See `README.md`.
#![windows_subsystem = "windows"]

use std::{path::Path, process::ExitCode};

use plugin_api::{
    Reply,
    sharing::{Question, Step},
};
use plugin_sharing::{
    desk::Desk,
    files::{Code, Kept, look},
    nearby::{Around, Book},
    network::{address, door, pc_name},
    page::{self, Order},
    quick::{self, Me},
};

fn main() -> ExitCode {
    // The first argument is the folder of the app, as for every plugin.
    let kept = std::env::args_os().nth(1).filter(|data| !data.is_empty()).map(|data| Kept::new(Path::new(&data)));
    let (desk, book) = (Desk::new(kept.unwrap_or_default()), Book::default());
    match plugin_api::serve("sharing", move |question, reply| answer(question, reply, &desk, &book)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

fn answer(question: Question, reply: &Reply, desk: &Desk, book: &Book) -> Result<(), Code> {
    let stopped = || reply.is_cancelled();
    let tell = |event| _ = reply.part(&event);
    match question {
        Question::Nearby { into, search, known } => {
            Around { into: &into, search, known: known.as_deref(), desk, book, tell: &tell, stopped: &stopped }.run()
        }
        Question::Send { device, only, items, known } => {
            let mut to = book.peer(&device).ok_or("not_reachable")?;
            to.known = only.or(to.known);
            let files = look(&items, &stopped)?;
            quick::send(&quick::Order {
                to: &to,
                me: &Me::new(&pc_name())?,
                files: &files,
                known: known.as_deref(),
                key: if known.is_some() { desk.kept.key() } else { None },
                stopped: &stopped,
                tell: &|step: Step| _ = reply.part(&step),
            })
        }
        Question::Page { items, into } => {
            page::serve(&door::open(address()?)?, Order { items, into, desk, tell: &tell, stopped: &stopped })
        }
        Question::Answer { request, accept } => {
            desk.answer(request, accept);
            Ok(())
        }
    }
}
