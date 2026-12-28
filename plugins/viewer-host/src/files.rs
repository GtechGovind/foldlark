//! The files that are open now. The app may ask about the same one many times, from several threads.

use std::{
    collections::VecDeque,
    os::windows::io::{FromRawHandle, OwnedHandle},
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};

use backend_system::media::SharedMemory;
use plugin_api::viewer::{Answer, File, Found, Kind, Question, What};

use crate::{Fail, font::Font, icon::Icon, limited, media::Media, model::Model, pdf::Pdf, stream::Input};

/// The app shows one or two at a time.
const MOST_OPEN: usize = 4;

enum Open {
    Pdf(Pdf),
    Font(Font),
    Icon(Icon),
    Model(Model),
    Media(Box<Media>),
}

/// An open file with its number. The lock lets one question at a time use it.
type Slot = Arc<Mutex<Option<Open>>>;

static OPEN: LazyLock<Mutex<VecDeque<(u64, Slot)>>> = LazyLock::new(Mutex::default);

/// Answers one question. Answers that come in parts go to `part`, which says false when nobody waits any more.
pub fn answer(question: Question, part: &mut dyn FnMut(Found) -> bool) -> Result<Answer, Fail> {
    let (file, what) = match question {
        Question::About { file, what } => (file, what),
        Question::Close(id) => {
            all().retain(|(open, _)| *open != id);
            return Ok(Answer::Done);
        }
    };
    // Both are taken first, so that they are closed whatever happens.
    let handle = take(file.handle);
    let canvas = match &what {
        What::Page { canvas, .. } | What::Model { canvas, .. } | What::Play { canvas, .. } => Some(*canvas),
        _ => None,
    };
    let canvas = canvas.map(|canvas| (take(canvas.handle), canvas.size as usize));
    let canvas = canvas.map(|(handle, size)| SharedMemory::open(handle, size)).transpose();
    let canvas = canvas.map_err(|_| "windows_error")?;

    let slot = slot(file.id);
    let mut open = slot.lock().unwrap_or_else(PoisonError::into_inner);
    if open.is_none() {
        if matches!(what, What::Play { seek: None, .. }) {
            // Closed in between, so where it was is forgotten. The app asks again and says where to go on.
            return Err("not_open");
        }
        let input = Input::new(handle.into()).map_err(|_| "windows_error")?;
        *open = Some(Open::new(&file, input)?);
    }
    let open = open.as_mut().ok_or("damaged")?;
    open.answer(what, canvas.as_ref(), part)
}

fn take(handle: u64) -> OwnedHandle {
    // SAFETY: the app has just opened it in this process, for this question alone.
    unsafe { OwnedHandle::from_raw_handle(handle as *mut _) }
}

fn all() -> MutexGuard<'static, VecDeque<(u64, Slot)>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn slot(id: u64) -> Slot {
    let mut all = all();
    if let Some(at) = all.iter().position(|(open, _)| *open == id) {
        // The last one used is the last one to go.
        let found = all.remove(at).unwrap_or_else(|| (id, Slot::default()));
        let slot = found.1.clone();
        all.push_back(found);
        return slot;
    }
    if all.len() >= MOST_OPEN {
        all.pop_front();
    }
    let slot = Slot::default();
    all.push_back((id, slot.clone()));
    slot
}

impl Open {
    fn new(file: &File, input: Input) -> Result<Self, Fail> {
        Ok(match file.kind {
            Kind::Pdf => Self::Pdf(Pdf::open(input, file.password.as_deref())?),
            Kind::Font => Self::Font(Font::open(&input)?),
            Kind::Icon => Self::Icon(Icon::open(&input)?),
            Kind::Model => Self::Model(Model::open(&input, &file.ending)?),
            Kind::Media => Self::Media(Box::new(Media::open(input, &file.ending)?)),
        })
    }

    fn answer(
        &mut self,
        what: What,
        canvas: Option<&SharedMemory>,
        part: &mut dyn FnMut(Found) -> bool,
    ) -> Result<Answer, Fail> {
        let picture = match (&mut *self, what) {
            (Self::Pdf(pdf), What::Open) => return pdf.pages(),
            (Self::Pdf(pdf), What::Page { page, width, .. }) => pdf.draw(page, width)?,
            (Self::Pdf(pdf), What::Letters { page }) => return Ok(Answer::Letters(pdf.letters(page))),
            (Self::Pdf(pdf), What::Find { words }) => {
                pdf.find(&words, part);
                return Ok(Answer::Done);
            }
            (Self::Font(font), What::Open) => return Ok(font.pages()),
            (Self::Font(font), What::Page { page, width, .. }) => font.draw(page, width)?,
            (Self::Font(font), What::Letters { page }) => return Ok(Answer::Letters(font.letters(page))),
            (Self::Font(font), What::Find { words }) => {
                font.find(&words, part);
                return Ok(Answer::Done);
            }
            (Self::Icon(icon), What::Open) => return Ok(icon.sizes()),
            (Self::Icon(icon), What::Page { page, .. }) => icon.draw(page)?,
            (Self::Model(model), What::Open) => return Ok(model.facts()),
            (Self::Model(model), What::Model { view, width, height, .. }) => {
                let (width, height) = limited(width, height);
                model.draw(view, width, height)
            }
            (Self::Media(media), What::Open) => return Ok(media.facts()),
            (Self::Media(media), What::Play { seek, width, height, .. }) => {
                let canvas = canvas.ok_or("windows_error")?;
                let (width, height) = limited(width, height);
                let part = media.next(seek, width, height, canvas.size())?;
                let picture = part.picture.map(|picture| picture.pixels).unwrap_or_default();
                let fits = canvas.write(0, &picture) && canvas.write(picture.len(), &part.sound);
                return if fits { Ok(Answer::Played(part.played)) } else { Err("too_large") };
            }
            _ => return Err("not_supported"),
        };
        let fits = canvas.is_some_and(|canvas| canvas.write(0, &picture.pixels));
        let (width, height) = (picture.width, picture.height);
        if fits { Ok(Answer::Drawn { width, height }) } else { Err("too_large") }
    }
}
