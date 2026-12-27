//! What a photo, a song or a document says about itself, as Windows shows it.

use std::path::Path;

use backend_core::search::Detail;
use windows::{
    Win32::{
        Foundation::{FILETIME, PROPERTYKEY, SYSTEMTIME},
        Storage::EnhancedStorage::{
            PKEY_Author, PKEY_Music_AlbumTitle, PKEY_Music_Artist, PKEY_Music_Genre, PKEY_Photo_CameraManufacturer,
            PKEY_Photo_CameraModel, PKEY_Photo_DateTaken, PKEY_Title,
        },
        System::{
            Com::{
                CoTaskMemFree,
                StructuredStorage::{PROPVARIANT, PropVariantToFileTime, PropVariantToStringAlloc},
            },
            Time::FileTimeToSystemTime,
            Variant::{PSTF_LOCAL, VT_EMPTY},
        },
        UI::Shell::PropertiesSystem::{GPS_BESTEFFORT, IPropertyStore, SHGetPropertyStoreFromParsingName},
    },
    core::HSTRING,
};

const KEYS: [(Detail, &PROPERTYKEY); 8] = [
    (Detail::Title, &PKEY_Title),
    (Detail::Artist, &PKEY_Music_Artist),
    (Detail::Album, &PKEY_Music_AlbumTitle),
    (Detail::Genre, &PKEY_Music_Genre),
    (Detail::Author, &PKEY_Author),
    (Detail::Camera, &PKEY_Photo_CameraManufacturer),
    (Detail::Camera, &PKEY_Photo_CameraModel),
    (Detail::Taken, &PKEY_Photo_DateTaken),
];

/// Only those the file has. Never changes it.
pub fn details_of(path: &Path) -> Result<Vec<(Detail, String)>, &'static str> {
    let path = HSTRING::from(path);
    // SAFETY: the path lives through the call.
    let store: IPropertyStore =
        unsafe { SHGetPropertyStoreFromParsingName(&path, None, GPS_BESTEFFORT) }.map_err(|_| "no_details")?;
    let read = |(detail, key): (Detail, &PROPERTYKEY)| {
        // SAFETY: `key` is a constant. The value frees itself.
        let value = unsafe { store.GetValue(key) }.ok()?;
        let text = if detail == Detail::Taken { day(&value) } else { text(&value) }?;
        Some((detail, text)).filter(|(_, text)| !text.is_empty())
    };
    Ok(KEYS.into_iter().filter_map(read).collect())
}

/// Several, such as two artists, have a sign between them.
fn text(value: &PROPVARIANT) -> Option<String> {
    if value.vt() == VT_EMPTY {
        return None;
    }
    // SAFETY: only reads `value`. The text is ours, and is copied before it is freed.
    unsafe {
        let text = PropVariantToStringAlloc(value).ok()?;
        let copy = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}

/// Such as 2024-05-31, by the clock of this PC.
fn day(value: &PROPVARIANT) -> Option<String> {
    // SAFETY: both only read their input and fill locals.
    let day = unsafe {
        let time: FILETIME = PropVariantToFileTime(value, PSTF_LOCAL).ok()?;
        let mut day = SYSTEMTIME::default();
        FileTimeToSystemTime(&time, &mut day).ok()?;
        day
    };
    Some(format!("{:04}-{:02}-{:02}", day.wYear, day.wMonth, day.wDay))
}
