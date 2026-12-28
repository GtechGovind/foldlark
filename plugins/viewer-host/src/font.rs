//! Fonts, shown as pages: a few lines in each of their styles, and then all their letters.

use plugin_api::viewer::{Answer, Found, Line};
use windows::{
    Win32::Graphics::{
        Direct2D::{
            Common::D2D1_COLOR_F, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, ID2D1DeviceContext, ID2D1SolidColorBrush,
        },
        DirectWrite::*,
    },
    core::{Error, HSTRING, Interface, Result as WindowsResult, w},
};
use windows_numerics::{Matrix3x2, Vector2};

use crate::{Fail, Picture, fitting, paper::Paper, pdf::places, stream::Input};

/// Fonts for Chinese have about 20 MB.
const MOST_BYTES: u64 = 256 << 20;
const MOST_STYLES: usize = 64;
/// All pages have this size and are drawn larger or smaller.
const PAGE: (f32, f32) = (900., 640.);
const EDGE: f32 = 44.;
const COLUMNS: usize = 12;
const ROWS: usize = 8;
const BLACK: D2D1_COLOR_F = D2D1_COLOR_F { r: 0.11, g: 0.11, b: 0.12, a: 1. };

/// Height of the letters, and the lines of the first page. `{}` is the name of the font.
const SAMPLE: [(f32, &str); 8] = [
    (40., "{}"),
    (30., "ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
    (30., "abcdefghijklmnopqrstuvwxyz"),
    (30., "0123456789  .,:;!?  ()[]  @#%&  +-=  $€£"),
    (14., "The quick brown fox jumps over the lazy dog."),
    (20., "The quick brown fox jumps over the lazy dog."),
    (28., "The quick brown fox jumps over the lazy dog."),
    (38., "The quick brown fox jumps over the lazy dog."),
];

pub struct Font {
    factory: IDWriteFactory5,
    loader: IDWriteInMemoryFontFileLoader,
    collection: IDWriteFontCollection1,
    styles: Vec<Style>,
    /// All letters of the first style.
    letters: Vec<char>,
}

struct Style {
    font: IDWriteFont,
    family: HSTRING,
    name: String,
}

// SAFETY: DirectWrite's objects may be used from any thread.
unsafe impl Send for Font {}

/// One piece of text on a page and its place.
struct Piece {
    text: String,
    size: f32,
    left: f32,
    top: f32,
    /// Letters in the table stand in the middle of a place this wide.
    middle: Option<f32>,
}

impl Font {
    pub fn open(input: &Input) -> Result<Self, Fail> {
        let bytes = input.read_all(MOST_BYTES)?;
        let font = Self::load(&bytes).map_err(|_| "damaged")?;
        if font.styles.is_empty() { Err("damaged") } else { Ok(font) }
    }

    fn load(bytes: &[u8]) -> WindowsResult<Self> {
        // SAFETY: every object is alive, and the bytes outlive the calls that read them.
        unsafe {
            // Isolated, because the shared one asks a service that this process cannot reach.
            let factory: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let loader = factory.CreateInMemoryFontFileLoader()?;
            factory.RegisterFontFileLoader(&loader)?;
            let packed = factory.AnalyzeContainerType(bytes.as_ptr().cast(), bytes.len() as u32);
            let unpacked = (packed != DWRITE_CONTAINER_TYPE_UNKNOWN).then(|| unpack(&factory, packed, bytes));
            let unpacked = unpacked.transpose()?;
            let bytes = unpacked.as_deref().unwrap_or(bytes);
            // Without an owner it makes its own copy.
            let start = bytes.as_ptr().cast();
            let file = loader.CreateInMemoryFontFileReference(&factory, start, bytes.len() as u32, None)?;
            let all = factory.CreateFontSetBuilder()?;
            all.AddFontFile(&file)?;
            let collection = factory.CreateFontCollectionFromFontSet(&all.CreateFontSet()?)?;
            let styles = styles(&collection)?;
            let letters = styles.first().map(|style| letters(&style.font)).transpose()?.unwrap_or_default();
            Ok(Self { factory, loader, collection, styles, letters })
        }
    }

    pub fn pages(&self) -> Answer {
        Answer::Pages(vec![PAGE; self.styles.len() + self.letters.len().div_ceil(COLUMNS * ROWS)])
    }

    /// What is written on a page, and in which style.
    fn pieces(&self, page: usize) -> Option<(&Style, Vec<Piece>)> {
        if let Some(style) = self.styles.get(page) {
            return Some((style, self.sample(style)));
        }
        let letters = self.letters.chunks(COLUMNS * ROWS).nth(page - self.styles.len())?;
        let (wide, high) = ((PAGE.0 - 2. * EDGE) / COLUMNS as f32, (PAGE.1 - 2. * EDGE) / ROWS as f32);
        let pieces = letters.iter().enumerate().map(|(at, letter)| Piece {
            text: letter.to_string(),
            size: 32.,
            left: EDGE + (at % COLUMNS) as f32 * wide,
            top: EDGE + (at / COLUMNS) as f32 * high,
            middle: Some(wide),
        });
        Some((self.styles.first()?, pieces.collect()))
    }

    fn sample(&self, style: &Style) -> Vec<Piece> {
        let mut top = EDGE;
        let mut pieces = Vec::new();
        for (size, text) in SAMPLE {
            let text = text.replacen("{}", &style.name, 1);
            // Windows would take what is missing from another font.
            // SAFETY: the font is alive.
            let has = |letter: &char| unsafe { style.font.HasCharacter(u32::from(*letter)) }.is_ok_and(bool::from);
            let known = text.chars().filter(has).collect::<String>();
            if known.trim().chars().count() * 2 < text.chars().count() {
                continue;
            }
            pieces.push(Piece { text: known, size, left: EDGE, top, middle: None });
            top += size * 1.5 + 14.;
        }
        if pieces.is_empty() {
            // A font of signs, or of another script. Its own letters are the best sample.
            for (row, letters) in self.letters.chunks(14).take(5).enumerate() {
                let (text, top) = (letters.iter().collect(), EDGE + row as f32 * 104.);
                pieces.push(Piece { text, size: 44., left: EDGE, top, middle: None });
            }
        }
        pieces
    }

    fn layout(&self, style: &Style, piece: &Piece) -> WindowsResult<IDWriteTextLayout> {
        let text: Vec<u16> = piece.text.encode_utf16().collect();
        // SAFETY: every object is alive and the texts outlive the calls.
        unsafe {
            let format = self.factory.CreateTextFormat(
                &style.family,
                &self.collection,
                style.font.GetWeight(),
                style.font.GetStyle(),
                style.font.GetStretch(),
                piece.size,
                w!("en"),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            if piece.middle.is_some() {
                format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            }
            self.factory.CreateTextLayout(&text, &format, piece.middle.unwrap_or(PAGE.0 - 2. * EDGE), piece.size * 2.)
        }
    }

    pub fn draw(&self, page: u32, width: u32) -> Result<Picture, Fail> {
        let (style, pieces) = self.pieces(page as usize).ok_or("not_found")?;
        let (width, height) = fitting(width, PAGE.1 / PAGE.0);
        let scale = width as f32 / PAGE.0;
        let draw = |sheet: &ID2D1DeviceContext| {
            // SAFETY: every object is alive.
            unsafe {
                let ink: ID2D1SolidColorBrush = sheet.CreateSolidColorBrush(&BLACK, None)?;
                sheet.SetTransform(&Matrix3x2::scale(scale, scale));
                for piece in &pieces {
                    let layout = self.layout(style, piece)?;
                    let at = Vector2 { X: piece.left, Y: piece.top };
                    sheet.DrawTextLayout(at, &layout, &ink, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                }
                sheet.SetTransform(&Matrix3x2::identity());
            }
            Ok(())
        };
        let pixels = Paper::take()?.draw(width, height, draw).map_err(|_| "damaged")?;
        Ok(Picture { width, height, pixels })
    }

    pub fn letters(&self, page: u32) -> Vec<Line> {
        let Some((style, pieces)) = self.pieces(page as usize) else { return Vec::new() };
        pieces.iter().filter_map(|piece| self.line(style, piece).ok()).collect()
    }

    fn line(&self, style: &Style, piece: &Piece) -> WindowsResult<Line> {
        let layout = self.layout(style, piece)?;
        let mut edges = Vec::new();
        let mut at = 0;
        let mut place = |at: usize, after: bool| {
            let (mut x, mut y, mut around) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
            // SAFETY: the layout is alive and the pointers are to locals.
            unsafe { layout.HitTestTextPosition(at as u32, after, &mut x, &mut y, &mut around)? };
            edges.push((piece.left + x) / PAGE.0);
            WindowsResult::Ok(around.height)
        };
        let mut height: f32 = 0.;
        for letter in piece.text.chars() {
            height = height.max(place(at, false)?);
            at += letter.len_utf16();
        }
        place(at.saturating_sub(1), true)?;
        let (top, bottom) = (piece.top / PAGE.1, (piece.top + height) / PAGE.1);
        Ok(Line { text: piece.text.clone(), edges, top, bottom })
    }

    /// Like the search in a PDF file.
    pub fn find(&self, words: &str, found: &mut dyn FnMut(Found) -> bool) {
        let Answer::Pages(pages) = self.pages() else { return };
        for page in 0..pages.len() as u32 {
            let places = places(&self.letters(page), words);
            if !places.is_empty() && !found(Found { page, places }) {
                return;
            }
        }
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: both are alive. An error would only keep the font in memory.
        let _ = unsafe { self.factory.UnregisterFontFileLoader(&self.loader) };
    }
}

/// The font inside a file for the web.
///
/// # Safety
/// `factory` must be alive.
unsafe fn unpack(factory: &IDWriteFactory5, kind: DWRITE_CONTAINER_TYPE, bytes: &[u8]) -> WindowsResult<Vec<u8>> {
    // SAFETY: the stream is alive, and the piece that it lends is copied before it is given back.
    unsafe {
        let stream = factory.UnpackFontFile(kind, bytes.as_ptr().cast(), bytes.len() as u32)?;
        let size = stream.GetFileSize()?;
        if size > MOST_BYTES {
            return Err(Error::empty());
        }
        let (mut start, mut lent) = (std::ptr::null_mut(), std::ptr::null_mut());
        stream.ReadFileFragment(&mut start, 0, size, &mut lent)?;
        let unpacked = std::slice::from_raw_parts(start.cast::<u8>(), size as usize).to_vec();
        stream.ReleaseFileFragment(lent);
        Ok(unpacked)
    }
}

/// # Safety
/// `collection` must be alive.
unsafe fn styles(collection: &IDWriteFontCollection1) -> WindowsResult<Vec<Style>> {
    let mut styles = Vec::new();
    // SAFETY: every object is alive.
    unsafe {
        for at in 0..collection.GetFontFamilyCount() {
            let family: IDWriteFontFamily = collection.GetFontFamily(at)?.cast()?;
            let family_name = text(&family.GetFamilyNames()?)?;
            for at in 0..family.GetFontCount() {
                let font = family.GetFont(at)?;
                // Windows adds styles of its own that are not in the file.
                if font.GetSimulations() != DWRITE_FONT_SIMULATIONS_NONE || styles.len() >= MOST_STYLES {
                    continue;
                }
                let name = format!("{family_name} {}", text(&font.GetFaceNames()?)?);
                styles.push(Style { font, family: HSTRING::from(&family_name), name });
            }
        }
    }
    Ok(styles)
}

/// The English name, or else the first one.
///
/// # Safety
/// `names` must be alive.
unsafe fn text(names: &IDWriteLocalizedStrings) -> WindowsResult<String> {
    let (mut at, mut exists) = (0, false.into());
    // SAFETY: the pointers are to locals, and `text` has room for the zero at the end too.
    unsafe {
        names.FindLocaleName(w!("en-us"), &mut at, &mut exists)?;
        let at = if exists.as_bool() { at } else { 0 };
        let mut text = vec![0; names.GetStringLength(at)? as usize + 1];
        names.GetString(at, &mut text)?;
        text.pop();
        Ok(String::from_utf16_lossy(&text))
    }
}

fn letters(font: &IDWriteFont) -> WindowsResult<Vec<char>> {
    let font: IDWriteFont1 = font.cast()?;
    let mut count = 0;
    // SAFETY: the font is alive and the pointers are to locals. The first call only counts, which it calls an error.
    let ranges = unsafe {
        let _ = font.GetUnicodeRanges(None, &mut count);
        let mut ranges = vec![DWRITE_UNICODE_RANGE::default(); count as usize];
        font.GetUnicodeRanges(Some(&mut ranges), &mut count)?;
        ranges
    };
    let all = ranges.iter().flat_map(|range| (range.first..=range.last).filter_map(char::from_u32));
    let is_seen = |letter: &char| !letter.is_control() && !letter.is_whitespace();
    Ok(all.filter(is_seen).take(plugin_api::viewer::MAX_PAGES * COLUMNS * ROWS / 2).collect())
}
