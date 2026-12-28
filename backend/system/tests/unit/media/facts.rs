use super::super::samples::*;
use super::*;
use std::fs;
use windows::Win32::{Graphics::Imaging::GUID_ContainerFormatJpeg, Storage::FileSystem::FILE_ATTRIBUTE_OFFLINE};
use windows::{Win32::Storage::FileSystem::SetFileAttributesW, core::HSTRING};

/// Puts what a camera writes about date and rotation into a JPEG.
fn with_camera(jpeg: &[u8], date: &str, turn: u16) -> Vec<u8> {
    let entry = |id: u16, kind: u16, count: u32, value: [u8; 4]| {
        [&id.to_le_bytes()[..], &kind.to_le_bytes(), &count.to_le_bytes(), &value].concat()
    };
    let mut facts = b"II*\0\x08\0\0\0\x03\0".to_vec();
    facts.extend(entry(0x0110, 2, 6, 88u32.to_le_bytes()));
    facts.extend(entry(0x0112, 3, 1, u32::from(turn).to_le_bytes()));
    facts.extend(entry(0x8769, 4, 1, 50u32.to_le_bytes()));
    facts.extend([0; 4]);
    facts.extend(1u16.to_le_bytes());
    facts.extend(entry(0x9003, 2, 20, 68u32.to_le_bytes()));
    facts.extend([0; 4]);
    facts.extend(date.as_bytes());
    facts.push(0);
    facts.extend(b"Cam 1\0");
    let length = (facts.len() as u16 + 8).to_be_bytes();
    [&jpeg[..2], &[0xFF, 0xE1], &length, b"Exif\0\0", &facts, &jpeg[2..]].concat()
}

#[test]
fn a_photo_tells_its_size_and_when_it_was_taken() {
    let folder = TestFolder::new();
    let path = folder.path("photo.jpg");
    encode(&path, GUID_ContainerFormatJpeg, &quarters(400, 200), 1, 0).unwrap();
    let size = fs::metadata(&path).unwrap().len();
    assert_eq!(picture_facts(&path), Ok(PictureFacts { size, width: 400, height: 200, taken: None }));
    assert_eq!(photo_facts(&path).unwrap().1, None);

    let photo = with_camera(&fs::read(&path).unwrap(), "2024:05:06 07:08:09", 6);
    fs::write(&path, photo).unwrap();
    let (facts, camera) = photo_facts(&path).unwrap();
    assert_eq!(camera.as_deref(), Some("Cam 1"));
    assert_eq!((facts.width, facts.height), (200, 400));
    let seconds = facts.taken.unwrap().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
    // Cameras write no time zone, and Windows takes the one of this PC.
    assert!(seconds.abs_diff(1_714_979_289) <= 14 * 3600);
}

#[test]
fn files_without_facts_are_refused() {
    let folder = TestFolder::new();
    fs::write(folder.path("a.jpg"), b"no picture").unwrap();
    assert!(picture_facts(&folder.path("a.jpg")).is_err());
    assert_eq!(picture_facts(&folder.path("gone.jpg")), Err(MediaError::NotFound));
    let cloud = folder.path("cloud.jpg");
    encode(&cloud, GUID_ContainerFormatJpeg, &quarters(20, 20), 1, 0).unwrap();
    // SAFETY: a plain call with a path that outlives it.
    unsafe { SetFileAttributesW(&HSTRING::from(cloud.as_path()), FILE_ATTRIBUTE_OFFLINE) }.unwrap();
    assert_eq!(picture_facts(&cloud), Err(MediaError::CloudOnly));
}
