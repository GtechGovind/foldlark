//! Search inside files. The app starts this program when someone looks for text, and it closes a minute after
//! the last question.

#![windows_subsystem = "windows"]

mod documents;
mod find;
mod index;
mod look;
mod places;
mod read;

use std::{io, path::PathBuf};

use backend_core::search::{BuildDone, TextAsk, TextDone};
use plugin_api::{Reply, serve};
use serde::Serialize;

#[derive(Serialize)]
#[serde(untagged)]
enum Answer {
    Found(TextDone),
    Built(BuildDone),
}

fn main() -> io::Result<()> {
    let mut arguments = std::env::args_os().skip(1);
    let data = PathBuf::from(arguments.next().unwrap_or_default());
    if arguments.next().is_some_and(|kind| kind == documents::HELPER) {
        return documents::run();
    }
    let building = index::Building::default();
    serve("text-index", move |ask: TextAsk, reply: &Reply| match ask {
        TextAsk::Find(ask) => find::find(ask, &data, reply).map(Answer::Found),
        TextAsk::Build(ask) => index::build(&ask, &data, &building, reply).map(Answer::Built),
    })
}
