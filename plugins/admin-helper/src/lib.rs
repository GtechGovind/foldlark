//! Does one job from a fixed list with admin rights. Read the README first: it says who may attack this.

mod carry;
mod check;
mod files;
mod notes;
mod owner;

use std::{
    cell::RefCell,
    io,
    path::PathBuf,
    time::{Duration, Instant},
};

use backend_core::operations::{
    admin::{AdminWork, MOST_ITEMS},
    danger::ProtectedPlaces,
};
use backend_system::{
    folders::{admin_folder, is_link_error, places_of_windows},
    operations::OperationError,
};
use plugin_api::{AdminProgress, App};

/// A short code of what went wrong. The app turns it into words.
type Code = &'static str;
/// One entry for each item of the job.
type Codes = Vec<Option<Code>>;

/// How often the app hears how far the job is.
const TELL: Duration = Duration::from_millis(100);
const STOPPED: Code = "cancelled";

/// Where things are on this PC.
pub struct Places {
    pub protected: ProtectedPlaces,
    /// Where the notes about rights are. Only administrators may write there.
    pub notes: PathBuf,
}

impl Places {
    pub fn of_windows() -> io::Result<Self> {
        Ok(Self { protected: places_of_windows()?, notes: admin_folder()?.join("rights") })
    }
}

/// Does the job. An error means that nothing was changed.
pub fn run(work: AdminWork, app: &mut App, places: &Places) -> Result<Codes, Code> {
    let user = app.user.clone();
    let talk = Talk(RefCell::new(Told { app, done: AdminProgress::default(), last: Instant::now() }));
    let count = match &work {
        AdminWork::Copy(items) | AdminWork::Move(items) => items.len(),
        AdminWork::Delete(items) => items.len(),
        _ => 1,
    };
    if count > MOST_ITEMS {
        return Err("too_many");
    }
    match work {
        AdminWork::Copy(items) => carry::copy(&items, &talk, places),
        AdminWork::Move(items) => carry::move_all(&items, &talk, places),
        AdminWork::Delete(items) => files::delete(&items, &talk, places),
        AdminWork::New { into, name, is_folder } => files::new(&into, &name, is_folder, &talk),
        AdminWork::TakeOwnership(item) => owner::take(&item, &user, &talk, places),
        AdminWork::GiveBack(number) => owner::give_back(number, &user, &talk, places),
    }
}

/// Tells the app how far the job is, and hears whether to go on.
struct Talk<'a>(RefCell<Told<'a>>);

struct Told<'a> {
    app: &'a mut App,
    done: AdminProgress,
    last: Instant,
}

impl Talk<'_> {
    /// Call this between small steps. An error when the job should stop.
    fn add(&self, items: u64, bytes: u64) -> Result<(), Code> {
        let told = &mut *self.0.borrow_mut();
        told.done.items += items;
        told.done.bytes += bytes;
        if told.last.elapsed() < TELL {
            return Ok(());
        }
        let goes_on = told.app.progress(told.done);
        // Once stopped it stays stopped, because this is not set again.
        if goes_on {
            told.last = Instant::now();
        }
        if goes_on { Ok(()) } else { Err(STOPPED) }
    }

    fn is_stopped(&self) -> bool {
        self.add(0, 0).is_err()
    }
}

fn code(error: io::Error) -> Code {
    match error.kind() {
        _ if is_link_error(&error) => "changed",
        io::ErrorKind::Unsupported => "not_local",
        io::ErrorKind::InvalidInput => "bad_name",
        io::ErrorKind::Interrupted => STOPPED,
        _ => OperationError::from(error).code(),
    }
}
