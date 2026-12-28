//! PDF files. Windows draws their pages. It has no way to get their text, so that part is ours.

mod crypt;
mod filter;
mod font;
mod letters;
mod names;
mod object;
mod older;
mod store;

use std::sync::OnceLock;

use plugin_api::viewer::{Answer, Found, Line, MAX_FOUND, MAX_PAGES};
use windows::{
    Data::Pdf::PdfDocument,
    Storage::Streams::IRandomAccessStream,
    Win32::{
        Foundation::ERROR_WRONG_PASSWORD,
        System::WinRT::{BSOS_DEFAULT, CreateRandomAccessStreamOverStream, Pdf::PDF_RENDER_PARAMS},
    },
    core::{HRESULT, HSTRING, Interface},
};

use crate::{Fail, Picture, fitting, paper::Paper, stream::Input};
use object::{Dict, Object};
use store::Store;

/// The text of larger files is not looked at. Their pages still show.
const MOST_FOR_TEXT: u64 = 512 << 20;

/// How Windows says that a file is protected in a way that it does not know.
const UNKNOWN_PROTECTION: HRESULT = HRESULT(0x8004_8040_u32 as i32);

pub struct Pdf {
    document: PdfDocument,
    input: Input,
    password: String,
    /// Found when somebody searches or selects for the first time.
    text: OnceLock<Option<Text>>,
}

struct Text {
    store: Store,
    pages: Vec<store::Page>,
}

impl Pdf {
    pub fn open(input: Input, password: Option<&str>) -> Result<Self, Fail> {
        let mut document = load(&input, password);
        if document.as_ref().is_err_and(|error| error.code() == UNKNOWN_PROTECTION) {
            let wrong = if password.is_some() { "wrong_password" } else { "needs_password" };
            let bytes = input.read_all(MOST_FOR_TEXT)?;
            // Other kinds need a certificate or a server.
            let is_known = |facts: &Dict| facts.get("Filter").and_then(Object::name) == Some("Standard");
            let facts = Store::protection(&bytes).filter(is_known).ok_or("unknown_protection")?;
            let changes = older::changes(&bytes, &facts, password.unwrap_or_default());
            // Windows asks for a password even when it is empty.
            document = load(&input.changed(changes.ok_or(wrong)?), Some(password.unwrap_or_default()));
        }
        let document = document.map_err(|error| match password {
            _ if error.code() != ERROR_WRONG_PASSWORD.to_hresult() => "damaged",
            Some(_) => "wrong_password",
            None => "needs_password",
        })?;
        Ok(Self { document, input, password: password.unwrap_or_default().into(), text: OnceLock::new() })
    }

    pub fn pages(&self) -> Result<Answer, Fail> {
        let count = self.document.PageCount().map_err(|_| "damaged")?;
        if count == 0 {
            return Err("damaged");
        }
        // A broken page still has its place, so that the numbers of the others stay right.
        let size = |page| self.size(page).unwrap_or((612., 792.));
        Ok(Answer::Pages((0..count.min(MAX_PAGES as u32)).map(size).collect()))
    }

    /// As it is shown, so with its turns.
    fn size(&self, page: u32) -> windows::core::Result<(f32, f32)> {
        let size = self.document.GetPage(page)?.Size()?;
        Ok((size.Width.max(1.), size.Height.max(1.)))
    }

    pub fn draw(&self, page: u32, width: u32) -> Result<Picture, Fail> {
        let page = self.document.GetPage(page).map_err(|_| "damaged")?;
        let size = page.Size().map_err(|_| "damaged")?;
        let (width, height) = fitting(width, size.Height / size.Width.max(1.));
        let how = PDF_RENDER_PARAMS {
            DestinationWidth: width,
            DestinationHeight: height,
            BackgroundColor: windows::Win32::Graphics::Direct2D::Common::D2D_COLOR_F { r: 1., g: 1., b: 1., a: 1. },
            IgnoreHighContrast: true,
            ..Default::default()
        };
        let paper = Paper::take()?;
        // SAFETY: the page and the sheet are alive, and `how` outlives the call.
        let pixels = paper.draw(width, height, |sheet| unsafe {
            paper.pdf.RenderPageToDeviceContext(&page.cast::<windows::core::IUnknown>()?, sheet, Some(&how))
        });
        Ok(Picture { width, height, pixels: pixels.map_err(|_| "damaged")? })
    }

    fn text(&self) -> Option<&Text> {
        self.text
            .get_or_init(|| {
                let store = Store::new(self.input.read_all(MOST_FOR_TEXT).ok()?, &self.password)?;
                Some(Text { pages: store.pages(), store })
            })
            .as_ref()
    }

    /// Nothing when the page has only pictures.
    pub fn letters(&self, page: u32) -> Vec<Line> {
        self.text()
            .and_then(|text| Some(letters::read(text.pages.get(page as usize)?, &text.store)))
            .unwrap_or_default()
    }

    /// Gives each page that has `words` to `found`, until that says false.
    pub fn find(&self, words: &str, found: &mut dyn FnMut(Found) -> bool) {
        let Some(text) = self.text() else { return };
        let mut left = MAX_FOUND;
        for (number, page) in text.pages.iter().enumerate() {
            let mut places = places(&letters::read(page, &text.store), words);
            places.truncate(left);
            left -= places.len();
            // An empty one says that the search goes on.
            let is_wanted = !places.is_empty() || number % 50 == 0;
            if is_wanted && !found(Found { page: number as u32, places }) || left == 0 {
                return;
            }
        }
    }
}

fn load(input: &Input, password: Option<&str>) -> windows::core::Result<PdfDocument> {
    // SAFETY: the stream is alive, and Windows keeps it as long as it needs it.
    let stream: IRandomAccessStream = unsafe { CreateRandomAccessStreamOverStream(&input.stream(), BSOS_DEFAULT)? };
    match password {
        Some(password) => PdfDocument::LoadFromStreamWithPasswordAsync(&stream, &HSTRING::from(password))?.join(),
        None => PdfDocument::LoadFromStreamAsync(&stream)?.join(),
    }
}

/// Where `words` are, also when they go on in the next line. Large and small letters are the same.
pub fn places(lines: &[Line], words: &str) -> Vec<(u32, u32, u32)> {
    let small =
        |letter: char| if letter.is_whitespace() { ' ' } else { letter.to_lowercase().next().unwrap_or(letter) };
    let wanted: Vec<char> = words.split_whitespace().collect::<Vec<_>>().join(" ").chars().map(small).collect();
    let Some(first) = wanted.first() else { return Vec::new() };
    let mut all: Vec<(char, u32, u32)> = Vec::new();
    for (line, text) in (0..).zip(lines) {
        for (at, letter) in (0..).zip(text.text.chars()) {
            all.push((small(letter), line, at));
        }
        if all.last().is_some_and(|last| last.0 != ' ') {
            all.push((' ', line, text.text.chars().count() as u32));
        }
    }
    let (mut places, mut at) = (Vec::new(), 0);
    while at + wanted.len() <= all.len() {
        let here = &all[at..at + wanted.len()];
        if here[0].0 != *first || !here.iter().zip(&wanted).all(|(letter, wanted)| letter.0 == *wanted) {
            at += 1;
            continue;
        }
        for part in here.chunk_by(|one, next| one.1 == next.1) {
            let (line, from, last) = (part[0].1, part[0].2, part[part.len() - 1].2);
            // The space between two lines is in neither of them.
            let end = (last + 1).min(lines[line as usize].text.chars().count() as u32);
            if from < end {
                places.push((line, from, end));
            }
        }
        at += wanted.len();
    }
    places
}

#[cfg(test)]
#[path = "../../tests/unit/pdf.rs"]
mod tests;
