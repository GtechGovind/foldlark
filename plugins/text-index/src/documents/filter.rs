//! The text of a document, from the filter that is installed in Windows for its kind.

use std::path::Path;

use windows::{
    Win32::{
        Storage::IndexServer::{
            CHUNK_EOP, CHUNK_NO_BREAK, CHUNK_TEXT, FILTER_E_EMBEDDING_UNAVAILABLE, FILTER_E_LINK_UNAVAILABLE,
            FILTER_S_LAST_TEXT, IFILTER_INIT_CANON_PARAGRAPHS, IFILTER_INIT_CANON_SPACES,
            IFILTER_INIT_HARD_LINE_BREAKS, IFilter, STAT_CHUNK,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, IPersistStream, IStream, STGM_READ,
                STGM_SHARE_DENY_NONE,
            },
            Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_SZ, RegGetValueW},
        },
        UI::Shell::{PropertiesSystem::IInitializeWithStream, SHCreateStreamOnFileEx},
    },
    core::{GUID, HRESULT, HSTRING, Interface, PCWSTR, PWSTR},
};

/// More text than any document people write. It keeps an answer below what a message may hold.
const LARGEST: usize = 4 << 20;
/// Pieces of text without any letters before a filter is taken for broken.
const EMPTY: usize = 10_000;

pub fn text_of(path: &Path) -> Result<String, &'static str> {
    let filter = open(path).ok_or("no_filter")?;
    let flags = IFILTER_INIT_CANON_PARAGRAPHS.0 | IFILTER_INIT_CANON_SPACES.0 | IFILTER_INIT_HARD_LINE_BREAKS.0;
    let mut answer = 0;
    // SAFETY: `answer` is a local, and no list of properties is passed, which means the content.
    HRESULT(unsafe { filter.Init(flags as u32, &[], &mut answer) }).ok().map_err(|_| "damaged")?;

    let mut text = String::new();
    let mut empty = 0;
    while text.len() < LARGEST && empty < EMPTY {
        let mut chunk = STAT_CHUNK::default();
        // SAFETY: `chunk` is the structure that the filter fills.
        let state = HRESULT(unsafe { filter.GetChunk(&mut chunk) });
        if state == FILTER_E_EMBEDDING_UNAVAILABLE || state == FILTER_E_LINK_UNAVAILABLE {
            // A picture or another document inside this one.
            empty += 1;
            continue;
        }
        if state.is_err() {
            // Usually the end. After text was read, an error only means that the rest is damaged.
            break;
        }
        if chunk.breakType != CHUNK_NO_BREAK && !text.is_empty() {
            text.push(if chunk.breakType.0 >= CHUNK_EOP.0 { '\n' } else { ' ' });
        }
        let before = text.len();
        if chunk.flags.0 & CHUNK_TEXT.0 != 0 {
            read_chunk(&filter, &mut text);
        }
        empty = if text.len() > before { 0 } else { empty + 1 };
    }
    Ok(text)
}

fn read_chunk(filter: &IFilter, text: &mut String) {
    let mut units = [0_u16; 4096];
    while text.len() < LARGEST {
        // One is kept free, because some filters write a zero behind the text.
        let mut length = units.len() as u32 - 1;
        // SAFETY: the filter is told how much room there is.
        let state = HRESULT(unsafe { filter.GetText(&mut length, PWSTR(units.as_mut_ptr())) });
        if state.is_err() || length == 0 {
            return;
        }
        let read = &units[..units.len().min(length as usize)];
        let letters = char::decode_utf16(read.iter().copied()).map(|letter| letter.unwrap_or(' '));
        // Some filters end lines like old typewriters.
        text.extend(letters.filter(|letter| *letter != '\0').map(|letter| if letter == '\r' { '\n' } else { letter }));
        if state == FILTER_S_LAST_TEXT {
            return;
        }
    }
}

/// The filter for the ending of `path`, with the file given to it. `LoadIFilter` of Windows does the same, but it
/// cannot give files to newer filters, such as the one for PDF.
fn open(path: &Path) -> Option<IFilter> {
    let handler = registered(&format!(".{}\\PersistentHandler", path.extension()?.to_str()?))?;
    let filter = registered(&format!("CLSID\\{handler}\\PersistentAddinsRegistered\\{{{:?}}}", IFilter::IID))?;
    let id = GUID::try_from(filter.trim_matches(['{', '}'])).ok()?;
    let name = HSTRING::from(path);
    let read_only = STGM_READ | STGM_SHARE_DENY_NONE;
    // SAFETY: the name lives through all calls, and every object counts its own users.
    unsafe {
        let filter: IFilter = CoCreateInstance(&id, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = || -> Option<IStream> { SHCreateStreamOnFileEx(&name, read_only.0, 0, false, None).ok() };
        if let Ok(new) = filter.cast::<IInitializeWithStream>() {
            new.Initialize(&stream()?, STGM_READ.0).ok()?;
        } else if let Ok(old) = filter.cast::<IPersistStream>() {
            old.Load(&stream()?).ok()?;
        } else {
            filter.cast::<IPersistFile>().ok()?.Load(&name, read_only).ok()?;
        }
        Some(filter)
    }
}

/// A text that programs left in the registry for others.
fn registered(key: &str) -> Option<String> {
    let mut units = [0_u16; 128];
    let mut size = size_of_val(&units) as u32;
    let into = Some(units.as_mut_ptr().cast());
    // SAFETY: Windows is told how much room there is, and only reads the key.
    let read = unsafe {
        RegGetValueW(HKEY_CLASSES_ROOT, &HSTRING::from(key), PCWSTR::null(), RRF_RT_REG_SZ, None, into, Some(&mut size))
    };
    read.ok().ok()?;
    let length = units.iter().position(|unit| *unit == 0)?;
    String::from_utf16(&units[..length]).ok()
}
