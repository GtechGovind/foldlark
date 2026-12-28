//! Answers the app's questions about sharing. See `README.md`.
#![windows_subsystem = "windows"]

use std::process::ExitCode;

use plugin_api::{
    Reply,
    sharing::{Question, Step},
};
use plugin_sharing::{
    desk::Desk,
    files::{Code, look},
    nearby::{Around, Book},
    network::{address, door, pc_name},
    page::{self, Order},
    quick::{self, Me},
};

fn main() -> ExitCode {
    let (desk, book) = (Desk::default(), Book::default());
    match plugin_api::serve("sharing", move |question, reply| answer(question, reply, &desk, &book)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

fn answer(question: Question, reply: &Reply, desk: &Desk, book: &Book) -> Result<(), Code> {
    let stopped = || reply.is_cancelled();
    let tell = |event| _ = reply.part(&event);
    match question {
        Question::Nearby { into, search } => {
            Around { into: &into, search, desk, book, tell: &tell, stopped: &stopped }.run()
        }
        Question::Send { device, items } => {
            let to = book.address(&device).ok_or("not_reachable")?;
            let files = look(&items, &stopped)?;
            quick::send(to, &Me::new(&pc_name())?, &files, &stopped, &|step: Step| _ = reply.part(&step))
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
