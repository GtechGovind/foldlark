//! Icons of entries as plain pixels, and texts that are kept in program files.

use backend_system::media::{Pixels, load_icon_in};
use plugin_api::shell::Image;
use windows::{
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject,
            GetDIBits, GetObjectW, HBITMAP,
        },
        System::Environment::ExpandEnvironmentStringsW,
        UI::Shell::{IShellItem, IShellItemImageFactory, PathParseIconLocationW, SHLoadIndirectString, SIIGBF},
    },
    core::{HSTRING, Interface, PWSTR},
};

/// The longest side of an icon in a menu. Twice the size it has at 100%.
pub const ICON: u32 = 40;
/// Larger ones in a menu are no icons.
const MOST: i32 = 64;
/// Windows has a few small numbers in place of a picture, such as "let the add-on draw it".
const LAST_NUMBER: isize = 11;

/// The picture of an entry in a menu of Windows. `None` also when the program draws it itself.
pub fn from_menu(bitmap: HBITMAP) -> Option<Image> {
    if (-1..=LAST_NUMBER).contains(&(bitmap.0 as isize)) {
        return None;
    }
    from_bitmap(bitmap, MOST)
}

/// The pixels of a picture. `None` when a side is longer than `most`.
pub fn from_bitmap(bitmap: HBITMAP, most: i32) -> Option<Image> {
    let mut about = BITMAP::default();
    // SAFETY: `about` has the size we say. A wrong bitmap gives 0.
    let got = unsafe { GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut about).cast())) };
    let (width, height) = (about.bmWidth, about.bmHeight.abs());
    if got == 0 || !(1..=most).contains(&width) || !(1..=most).contains(&height) {
        return None;
    }
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Below zero means that the top row comes first.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0; (width * height * 4) as usize];
    // SAFETY: `pixels` has room for all rows in the form that `info` asks for.
    let rows = unsafe {
        let screen = CreateCompatibleDC(None);
        let to = Some(pixels.as_mut_ptr().cast());
        let rows = GetDIBits(screen, bitmap, 0, height as u32, to, &mut info, DIB_RGB_COLORS);
        let _ = DeleteDC(screen);
        rows
    };
    (rows == height).then(|| Image { width: width as u32, height: height as u32, rgba: straight(pixels) })
}

/// From blue, green, red and alpha, with the colours already darkened by alpha, to what we send.
fn straight(mut pixels: Vec<u8>) -> Vec<u8> {
    // Old pictures know no alpha and leave it empty.
    let is_solid = pixels.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        match pixel[3] {
            _ if is_solid => pixel[3] = u8::MAX,
            0 | u8::MAX => {}
            alpha => {
                for part in &mut pixel[..3] {
                    *part = (u16::from(*part) * 255 / u16::from(alpha)).min(255) as u8;
                }
            }
        }
    }
    pixels
}

/// The picture that Windows, or the program that knows this kind of file, has for it.
pub fn picture_of(item: &IShellItem, edge: u32, what: SIIGBF) -> Option<Image> {
    let edge = i32::try_from(edge).ok()?;
    // SAFETY: the item is alive. The picture is ours and is freed after it was copied.
    unsafe {
        let pictures: IShellItemImageFactory = item.cast().ok()?;
        let picture = pictures.GetImage(SIZE { cx: edge, cy: edge }, what).ok()?;
        let image = from_bitmap(picture, edge);
        let _ = DeleteObject(picture.into());
        image
    }
}

/// The icon at a place as the registry writes it: a file, and often a comma and a number.
pub fn icon_at(place: &str) -> Option<Image> {
    let mut path: Vec<u16> = expanded(place.trim().trim_start_matches('@')).encode_utf16().collect();
    path.retain(|unit| *unit != u16::from(b'"'));
    // The call cuts the text, and expects room for a full path.
    path.resize(path.len().max(260) + 1, 0);
    // SAFETY: the text ends with a zero and has the room that the call expects.
    let number = unsafe { PathParseIconLocationW(PWSTR(path.as_mut_ptr())) };
    let end = path.iter().position(|unit| *unit == 0)?;
    let path = String::from_utf16_lossy(&path[..end]);
    load_icon_in(path.as_ref(), number, ICON).ok().map(image)
}

pub fn image(pixels: Pixels) -> Image {
    Image { width: pixels.width, height: pixels.height, rgba: pixels.rgba }
}

/// The text itself, when `text` only says where it is, such as `@shell32.dll,-8506`.
pub fn full_text(text: &str) -> String {
    if !text.starts_with('@') {
        return text.into();
    }
    let mut full = [0; 512];
    // SAFETY: both texts live through the call, and Windows gets the length of `full`.
    if unsafe { SHLoadIndirectString(&HSTRING::from(text), &mut full, None) }.is_err() {
        return String::new();
    }
    let end = full.iter().position(|unit| *unit == 0).unwrap_or(full.len());
    String::from_utf16_lossy(&full[..end])
}

/// Puts the real folder in the place of names such as `%SystemRoot%`.
fn expanded(text: &str) -> String {
    let from = HSTRING::from(text);
    let mut full = vec![0; 1024];
    // SAFETY: both texts live through the call, and Windows gets the length of `full`.
    let length = unsafe { ExpandEnvironmentStringsW(&from, Some(&mut full)) } as usize;
    match full.get(..length.saturating_sub(1)) {
        Some(full) if length > 0 => String::from_utf16_lossy(full),
        _ => text.into(),
    }
}

#[cfg(test)]
#[path = "../tests/unit/pictures.rs"]
mod tests;
