use super::{
    super::{
        load_picture, photo_facts,
        picture::Pixels,
        samples::{CAMERA, GIF, TestFolder, WEBP, encode, quarters, seen},
    },
    *,
};
use std::fs;

fn change() -> PictureChange {
    PictureChange::default()
}

/// Converts `name` into `new`, and gives the pixels of the result.
fn convert(folder: &TestFolder, name: &str, new: &str, change: PictureChange) -> Pixels {
    let bytes = convert_picture(&folder.path(name), &change, &|| false).unwrap().expect("nothing to change");
    fs::write(folder.path(new), bytes).unwrap();
    load_picture(&folder.path(new), 8192, &|| false).unwrap()
}

#[test]
fn pictures_shrink_turn_and_change_their_kind() {
    let folder = TestFolder::new();
    encode(&folder.path("a.png"), GUID_ContainerFormatPng, &quarters(400, 200), 1, 0).unwrap();
    let small = convert(&folder, "a.png", "small.png", PictureChange { longest: Some(100), ..change() });
    assert_eq!((small.width, small.height, seen(&small).as_str()), (100, 50, "rgbw"));
    let right = convert(&folder, "a.png", "right.png", PictureChange { turn: Turn::Right, ..change() });
    assert_eq!((right.width, right.height, seen(&right).as_str()), (200, 400, "brwg"));
    let left = convert(&folder, "a.png", "left.png", PictureChange { turn: Turn::Left, ..change() });
    assert_eq!(seen(&left), "gwrb");
    for (format, start) in
        [(PictureFormat::Jpeg, &b"\xFF\xD8"[..]), (PictureFormat::Tiff, b"II"), (PictureFormat::Png, b"\x89P")]
    {
        // Every Windows can read this kind.
        encode(&folder.path("a.bmp"), GUID_ContainerFormatBmp, &quarters(64, 64), 1, 0).unwrap();
        let new = convert(&folder, "a.bmp", "new", PictureChange { format: Some(format), ..change() });
        assert_eq!((new.width, seen(&new).as_str()), (64, "rgbw"));
        assert!(fs::read(folder.path("new")).unwrap().starts_with(start));
    }
}

#[test]
fn a_photo_held_sideways_is_upright_afterwards_and_not_turned_twice() {
    let folder = TestFolder::new();
    encode(&folder.path("a.jpg"), GUID_ContainerFormatJpeg, &quarters(400, 200), 6, 0).unwrap();
    let before = load_picture(&folder.path("a.jpg"), 8192, &|| false).unwrap();
    let after = convert(&folder, "a.jpg", "b.jpg", PictureChange { longest: Some(200), ..change() });
    assert_eq!((after.width, after.height, seen(&after)), (100, 200, seen(&before)));
    // Turned back by the user, it lies as the pixels did.
    let back = convert(&folder, "a.jpg", "c.jpg", PictureChange { turn: Turn::Left, ..change() });
    assert_eq!((back.width, seen(&back).as_str()), (400, "rgbw"));
}

#[test]
fn details_stay_unless_they_should_go() {
    let folder = TestFolder::new();
    encode(&folder.path("a.jpg"), GUID_ContainerFormatJpeg, &quarters(400, 200), 6, 0).unwrap();
    let camera = |name: &str| photo_facts(&folder.path(name)).unwrap().1;
    assert_eq!(camera("a.jpg").as_deref(), Some(CAMERA));
    convert(&folder, "a.jpg", "small.jpg", PictureChange { longest: Some(100), ..change() });
    assert_eq!(camera("small.jpg").as_deref(), Some(CAMERA));
    convert(&folder, "a.jpg", "other.tif", PictureChange { format: Some(PictureFormat::Tiff), ..change() });
    assert_eq!(camera("other.tif").as_deref(), Some(CAMERA));

    let bare = PictureChange { without_details: true, ..change() };
    let pixels = convert(&folder, "a.jpg", "bare.jpg", bare);
    assert_eq!(camera("bare.jpg"), None);
    let bytes = fs::read(folder.path("bare.jpg")).unwrap();
    assert!(!bytes.windows(6).any(|part| part == b"Pocket") && !bytes.windows(4).any(|part| part == b"Exif"));
    // Held sideways or not, it looks the same without the note about it.
    assert_eq!(seen(&pixels), seen(&load_picture(&folder.path("a.jpg"), 8192, &|| false).unwrap()));
}

#[test]
fn see_through_pixels_turn_white_in_a_jpeg() {
    let folder = TestFolder::new();
    let imaging = imaging().unwrap();
    // SAFETY: test code with locals that outlive every call.
    let png = unsafe {
        let clear = [0u8, 0, 0, 0].repeat(64);
        let format = &GUID_WICPixelFormat32bppBGRA;
        let source: IWICBitmapSource =
            imaging.CreateBitmapFromMemory(8, 8, format, 32, &clear).unwrap().cast().unwrap();
        encode(&folder.path("x.png"), GUID_ContainerFormatPng, &quarters(8, 8), 1, 0).unwrap();
        let file = open_shared(&folder.path("x.png")).unwrap();
        let handle = file.as_raw_handle() as usize;
        let decoder =
            imaging.CreateDecoderFromFileHandle(handle, std::ptr::null(), WICDecodeMetadataCacheOnDemand).unwrap();
        write(&imaging, &decoder.GetFrame(0).unwrap(), &source, GUID_ContainerFormatPng, Details::None).unwrap()
    };
    fs::write(folder.path("clear.png"), png).unwrap();
    let jpeg = PictureChange { format: Some(PictureFormat::Jpeg), ..change() };
    let white = convert(&folder, "clear.png", "white.jpg", jpeg);
    assert!(white.rgba.iter().all(|part| *part > 250), "{:?}", &white.rgba[..4]);
}

#[test]
fn what_would_lose_something_is_refused() {
    let folder = TestFolder::new();
    fs::write(folder.path("a.gif"), GIF).unwrap();
    fs::write(folder.path("a.webp"), WEBP).unwrap();
    fs::write(folder.path("a.txt"), "no picture").unwrap();
    encode(&folder.path("a.png"), GUID_ContainerFormatPng, &quarters(40, 20), 1, 0).unwrap();
    let try_it = |name: &str, change| convert_picture(&folder.path(name), &change, &|| false);
    let small = PictureChange { longest: Some(10), ..change() };
    assert_eq!(try_it("a.gif", small), Err(MediaError::ManyPictures));
    assert_eq!(try_it("a.webp", small), Err(MediaError::NoCodec));
    assert_eq!(try_it("a.txt", small), Err(MediaError::NoCodec));
    assert_eq!(try_it("gone.png", small), Err(MediaError::NotFound));
    // Saving it once more would only make it worse.
    assert_eq!(try_it("a.png", PictureChange { longest: Some(40), ..change() }), Ok(None));
}
