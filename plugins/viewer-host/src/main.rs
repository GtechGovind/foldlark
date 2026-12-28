//! Opens files that could be dangerous, locked away from everything else. The app sends the open file and gets
//! back pictures, text and sound.

#![windows_subsystem = "windows"]

mod files;
mod font;
mod icon;
mod media;
mod model;
mod paper;
mod pdf;
mod picture;
mod stream;

use std::io;

use plugin_api::{Reply, serve};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

use picture::{Picture, fitting, limited};

/// Why something did not work, as a code that the app has a text for.
type Fail = &'static str;

#[cfg(test)]
#[path = "../tests/unit/samples.rs"]
mod samples;

fn main() -> io::Result<()> {
    // Holds for all threads as long as this one lives, and it waits for the others.
    // SAFETY: called once, before anything else of Windows' objects.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }?;
    serve("viewer-host", |question, reply: &Reply| files::answer(question, &mut |found| reply.part(&found)))
}
