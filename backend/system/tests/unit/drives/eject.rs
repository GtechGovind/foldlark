//! Only a small disc image made here is ejected, and it never gets a letter. Real drives are only asked.

use std::{
    fs,
    io::Read,
    process::{Command, Stdio},
};

use super::*;
use crate::{
    drives::image::{attach, is_image, mount},
    folders::{FolderWatch, test_folder::TestFolder},
    signal::Signal,
};

/// The smallest disc image Windows can read: one folder with one file.
fn disc() -> Vec<u8> {
    const SECTOR: usize = 2048;
    let mut disc = vec![0; SECTOR * 200];
    let both = |value: u32| [value.to_le_bytes(), value.to_be_bytes()].concat();
    let both_short = |value: u16| [value.to_le_bytes(), value.to_be_bytes()].concat();
    let record = |name: &[u8], sector: u32, size: u32, flags: u8| {
        let mut record = vec![0, 0];
        record.extend(both(sector));
        record.extend(both(size));
        record.extend([120, 1, 1, 0, 0, 0, 0, flags, 0, 0]);
        record.extend(both_short(1));
        record.push(name.len() as u8);
        record.extend(name);
        record.resize(record.len().next_multiple_of(2), 0);
        record[0] = record.len() as u8;
        record
    };
    let mut put = |at: usize, bytes: &[u8]| disc[at..at + bytes.len()].copy_from_slice(bytes);
    let main = 16 * SECTOR;
    put(main, b"\x01CD001\x01\x00");
    put(main + 8, &[b' '; 64]);
    put(main + 40, b"TEST");
    put(main + 80, &both(200));
    put(main + 120, &both_short(1));
    put(main + 124, &both_short(1));
    put(main + 128, &both_short(SECTOR as u16));
    put(main + 132, &both(10));
    put(main + 140, &18_u32.to_le_bytes());
    put(main + 148, &19_u32.to_be_bytes());
    put(main + 156, &record(&[0], 20, SECTOR as u32, 2));
    put(main + 190, &[b' '; 623]);
    put(main + 881, &[1]);
    put(17 * SECTOR, b"\xffCD001\x01");
    put(18 * SECTOR, &[1, 0, 20, 0, 0, 0, 1, 0, 0, 0]);
    put(19 * SECTOR, &[1, 0, 0, 0, 0, 20, 0, 1, 0, 0]);
    let folder = [record(&[0], 20, 2048, 2), record(&[1], 20, 2048, 2), record(b"A.TXT;1", 21, 4, 0)].concat();
    put(20 * SECTOR, &folder);
    put(21 * SECTOR, b"test");
    disc
}

/// Never leaves an image behind, also when a check fails.
struct Mounted(String);

impl Drop for Mounted {
    fn drop(&mut self) {
        let _ = eject_media(&self.0);
    }
}

#[test]
fn an_image_is_mounted_and_ejected_and_who_uses_it_is_named() {
    let folder = TestFolder::new();
    let image = folder.0.join("small.iso");
    fs::write(&image, disc()).unwrap();
    let image = std::path::PathBuf::from(image.to_string_lossy().trim_start_matches(r"\\?\").to_owned());
    let device = match attach(&image, true) {
        Ok(device) => device,
        // Some PCs do not allow it. There is nothing to test then.
        Err(MountError::NeedsAdmin) => return,
        Err(error) => panic!("{error:?}"),
    };
    let _mounted = Mounted(device.clone());
    let file = format!(r"{device}\A.TXT");
    assert_eq!(fs::read(&file).unwrap(), b"test");
    assert!(can_eject(Path::new(&device)));

    // Another program has a file on it open. It is ours, and ends when its input does.
    let mut reader = Command::new("cmd")
        .args(["/d", "/c", &format!("set /p x=ready 3<{file}")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // It says so after the file is open.
    reader.stdout.as_mut().unwrap().read_exact(&mut [0; 5]).unwrap();
    let mut result = eject_device(&device);
    for _ in 0..4 {
        // A busy PC may not find the name in time. It must never eject, and find it when asked again.
        if result == Err(EjectError::InUse(Vec::new())) {
            result = eject_device(&device);
        }
    }
    assert_eq!(result, Err(EjectError::InUse(vec!["cmd".to_owned()])));
    drop(reader.stdin.take());
    reader.wait().unwrap();

    // A folder that is open in the app lets go by itself.
    let watched = std::path::PathBuf::from(device.replace(r"\\.\", r"\\?\") + "\\");
    let (ready, wait) = std::sync::mpsc::channel();
    let watching = std::thread::spawn(move || {
        let watch = FolderWatch::open(&watched).unwrap();
        ready.send(()).unwrap();
        watch.run(&Signal::new().unwrap(), &|| Duration::ZERO, &mut |_| {})
    });
    wait.recv().unwrap();
    assert_eq!(eject_device(&device), Ok(()));
    assert!(watching.join().unwrap().is_err());
    assert!(fs::read(&file).is_err());
    // The whole drive is gone, not only its disc, and the file is free again.
    let gone = || open_device(&device, 0).is_err();
    assert!((0..50).any(|_| gone() || {
        std::thread::sleep(Duration::from_millis(100));
        false
    }));
    fs::remove_file(&image).unwrap();
}

#[test]
fn the_drive_of_windows_stays_and_a_missing_one_says_so() {
    let windows = std::env::var("SystemDrive").unwrap() + "\\";
    // Windows may run from a USB drive, which this must never try.
    if !can_eject(Path::new(&windows)) {
        assert_eq!(eject_device(&device_name(Path::new(&windows))), Err(EjectError::BuiltIn));
    }
    assert_eq!(eject_device(r"\\.\NoSuchDrive"), Err(EjectError::Gone));
    assert!(!can_eject(Path::new(r"\\server\share\")));
}

#[test]
fn only_images_are_mounted() {
    let folder = TestFolder::new();
    assert!(is_image(Path::new("a.ISO")) && is_image(Path::new("b.vhdx")) && !is_image(Path::new("c.img")));
    assert_eq!(mount(&folder.0.join("missing.iso")).err(), Some(MountError::NotFound));
    let broken = folder.file("broken.iso");
    assert!(mount(Path::new(broken.to_string_lossy().trim_start_matches(r"\\?\"))).is_err());
}
