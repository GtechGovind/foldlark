//! How the user has set up Windows to see it better. The app follows it while it runs.

use std::io;

use backend_system::shell::watch_ease;
pub use backend_system::shell::{ContrastColors, Ease, languages};

use crate::Running;

/// Sends every change until the job is dropped. Sleeps in between.
pub fn watch() -> io::Result<Running<Ease>> {
    Running::start("ease", |events, cancel| {
        // Without a signal the app follows at its next start.
        let Ok(stop) = cancel.signal() else { return };
        watch_ease(&stop, &mut |ease| _ = events.send(ease));
    })
}
