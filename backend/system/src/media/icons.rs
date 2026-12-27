use super::{MediaError, Pixels, file::open_shared, picture::from_icon, use_com};
use std::{path::Path, sync::Once};
use windows::{
    Win32::{
        Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES},
        UI::{
            Controls::{IImageList, ILD_TRANSPARENT},
            Shell::{
                SHDefExtractIconW, SHFILEINFOW, SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW,
                SHGetImageList, SHIL_EXTRALARGE, SHIL_JUMBO, SHIL_LARGE, SHIL_SMALL,
            },
            WindowsAndMessaging::{DestroyIcon, HICON},
        },
    },
    core::HSTRING,
};

/// What an icon is wanted for.
#[derive(Clone, Copy, Debug)]
pub enum IconOf<'a> {
    Folder,
    /// Every file with this ending, such as "txt". Needs no file.
    Type(&'a str),
    /// A program or icon file with its own icon.
    Program(&'a Path),
}

/// The icon as pixels, at most `size` on each side. A program without an icon gives its type's.
pub fn load_icon(of: IconOf, size: u32) -> Result<Pixels, MediaError> {
    prepare_icons();
    let size = size.clamp(16, 256);
    match of {
        IconOf::Folder => system_icon("folder", FILE_ATTRIBUTE_DIRECTORY, size),
        IconOf::Type(ending) => system_icon(&format!(".{ending}"), FILE_ATTRIBUTE_NORMAL, size),
        IconOf::Program(path) => {
            // Only to be sure that it exists and is on this PC.
            open_shared(path)?;
            match icon_inside(path, size) {
                Some(icon) => from_icon(icon.0, size),
                None => {
                    let ending = path.extension().unwrap_or_default().to_string_lossy();
                    system_icon(&format!(".{ending}"), FILE_ATTRIBUTE_NORMAL, size)
                }
            }
        }
    }
}

/// Lets one thread load Windows' list of icons while the others wait.
///
/// Without this, Windows refuses icons to the threads that ask while the list is loading.
pub(crate) fn prepare_icons() {
    static READY: Once = Once::new();
    use_com();
    READY.call_once(|| {
        // If it fails, the next request for an icon returns the error.
        let _ = icon_index("folder", FILE_ATTRIBUTE_DIRECTORY);
    });
}

/// An icon that is freed when dropped.
struct Icon(HICON);

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: we own the icon and nobody uses it any more. A failure only leaks it.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

/// The first icon stored in the file. It is read as data: no code of the file runs.
fn icon_inside(path: &Path, size: u32) -> Option<Icon> {
    let mut icon = HICON::default();
    // SAFETY: the name lives during the call and `icon` is a local that Windows fills.
    let result = unsafe { SHDefExtractIconW(&HSTRING::from(path), 0, 0, Some(&mut icon), None, size) };
    (result.is_ok() && !icon.is_invalid()).then_some(Icon(icon))
}

/// The place of a name's icon in Windows' list, without looking for a real file.
fn icon_index(name: &str, attributes: FILE_FLAGS_AND_ATTRIBUTES) -> Result<i32, MediaError> {
    let mut info = SHFILEINFOW::default();
    let flags = SHGFI_SYSICONINDEX | SHGFI_USEFILEATTRIBUTES;
    // SAFETY: the name lives during the call, and the size given is the size of `info`.
    let found = unsafe {
        SHGetFileInfoW(&HSTRING::from(name), attributes, Some(&mut info), size_of::<SHFILEINFOW>() as u32, flags)
    };
    if found == 0 { Err(MediaError::Windows) } else { Ok(info.iIcon) }
}

/// The icon Windows uses for a name.
fn system_icon(name: &str, attributes: FILE_FLAGS_AND_ATTRIBUTES, size: u32) -> Result<Pixels, MediaError> {
    let index = icon_index(name, attributes)?;
    let list = match size {
        ..=16 => SHIL_SMALL,
        17..=32 => SHIL_LARGE,
        33..=48 => SHIL_EXTRALARGE,
        _ => SHIL_JUMBO,
    };
    let pixels = from_list(list, index, size)?;
    if list == SHIL_JUMBO && is_small_in_corner(&pixels) {
        return from_list(SHIL_EXTRALARGE, index, size);
    }
    Ok(pixels)
}

fn from_list(list: u32, index: i32, size: u32) -> Result<Pixels, MediaError> {
    // SAFETY: `list` is one of the lists Windows has. The icon is a copy that we own.
    let icon = unsafe {
        let icons: IImageList = SHGetImageList(list as i32)?;
        Icon(icons.GetIcon(index, ILD_TRANSPARENT.0)?)
    };
    from_icon(icon.0, size)
}

/// Old icons have no big version. Windows then draws the small one in a corner of an empty picture.
fn is_small_in_corner(pixels: &Pixels) -> bool {
    let (width, half) = (pixels.width as usize, pixels.width as usize / 2);
    pixels.rgba.as_chunks::<4>().0.iter().enumerate().all(|(index, pixel)| {
        let in_corner = index % width < half && index / width < half;
        in_corner || pixel[3] == 0
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn icons_come_in_the_wanted_size() {
        let program = Path::new(r"C:\Windows\explorer.exe");
        for of in [IconOf::Folder, IconOf::Type("txt"), IconOf::Type("no-such-type"), IconOf::Program(program)] {
            for size in [16, 32, 48, 256] {
                let icon = load_icon(of, size).unwrap();
                assert!(icon.width <= size && icon.width * 2 > size.min(48), "{of:?} {size} gave {}", icon.width);
                assert!(icon.rgba.as_chunks::<4>().0.iter().any(|pixel| pixel[3] > 0));
            }
        }
        assert_eq!(load_icon(IconOf::Program(Path::new(r"C:\no\such.exe")), 32), Err(MediaError::NotFound));
    }

    #[test]
    fn many_threads_can_ask_for_the_first_icon_at_once() {
        thread::scope(|scope| {
            let threads: Vec<_> = (0..16).map(|_| scope.spawn(|| load_icon(IconOf::Type("txt"), 32))).collect();
            assert!(threads.into_iter().all(|thread| thread.join().unwrap().is_ok()));
        });
    }
}
