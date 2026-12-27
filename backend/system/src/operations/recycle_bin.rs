//! Lists the Recycle Bin of this user and empties it.

use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    sync::mpsc::sync_channel,
    thread,
    time::{Duration, SystemTime},
};

use backend_core::{
    items::{Item, ItemKind, ItemPath},
    logs::{Job, events},
};
use windows::{
    Win32::{
        Foundation::{FILETIME, PROPERTYKEY},
        Storage::{
            EnhancedStorage::{PKEY_DateModified, PKEY_FileAttributes, PKEY_FileName, PKEY_Size},
            FileSystem::{
                FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM, GetDiskFreeSpaceExW,
                GetDriveTypeW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
            },
        },
        System::{
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
            WindowsProgramming::DRIVE_FIXED,
        },
        UI::Shell::{
            BHID_EnumItems, FOLDERID_RecycleBinFolder, IEnumShellItems, IShellItem, IShellItem2, KF_FLAG_DEFAULT,
            SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW, SHGetKnownFolderItem,
            SHQUERYRBINFO, SHQueryRecycleBinW,
        },
    },
    core::{GUID, HSTRING, Interface, PCWSTR, w},
};

use super::{
    OperationError,
    com::{on_com_thread, start_com_thread},
    items::{path_of, take_text},
};

/// Items sent to the caller at a time.
const BATCH: usize = 256;

/// `PSGUID_DISPLACED` from Microsoft's shlguid.h: the two facts only deleted items have.
const DELETED: GUID = GUID::from_u128(0x9b174b33_40ff_11d2_a27e_00c04fc30871);
const DELETED_FROM: PROPERTYKEY = PROPERTYKEY { fmtid: DELETED, pid: 2 };
const DELETED_AT: PROPERTYKEY = PROPERTYKEY { fmtid: DELETED, pid: 3 };

/// One deleted item that can still be restored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BinItem {
    /// Name, size and dates as they were before deleting.
    pub item: Item,
    /// Where it was, with its name.
    pub original: ItemPath,
    /// Where it is now. This names the item when restoring.
    pub in_bin: ItemPath,
    pub deleted: Option<SystemTime>,
}

/// Sends every item in the Recycle Bin of all drives to `found`, in batches.
pub fn list_recycle_bin(stopped: &dyn Fn() -> bool, found: &mut dyn FnMut(Vec<BinItem>)) -> Result<(), OperationError> {
    let (sender, batches) = sync_channel(2);
    thread::scope(|scope| {
        let worker = start_com_thread(scope, move || -> Result<(), OperationError> {
            // SAFETY: this is a COM thread, and every object is counted.
            let items: IEnumShellItems = unsafe {
                let bin: IShellItem = SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None)?;
                bin.BindToHandler(None, &BHID_EnumItems)?
            };
            let mut batch = Vec::new();
            loop {
                let mut next = [None];
                // SAFETY: `next` has room for the one item we ask for.
                unsafe { items.Next(&mut next, None)? };
                let [Some(item)] = next else { break };
                batch.extend(read_item(&item));
                // A failed send means the caller stopped listening.
                if batch.len() == BATCH && sender.send(std::mem::take(&mut batch)).is_err() {
                    return Ok(());
                }
            }
            if !batch.is_empty() {
                // As above: nobody listening is a normal end.
                let _ = sender.send(batch);
            }
            Ok(())
        })?;
        // The loop owns the receiver, so leaving it also ends the worker.
        for batch in batches {
            if stopped() {
                return Err(OperationError::Cancelled);
            }
            found(batch);
        }
        worker.join().map_err(|_| OperationError::Failed)?
    })
}

/// True when deleting `path` can be undone. USB sticks and network places have no Recycle Bin.
///
/// Windows may still refuse one item, for example when it is larger than the bin.
pub fn has_recycle_bin(path: &Path) -> bool {
    bin_capacity(path).is_some()
}

/// The most bytes the bin for `path` can hold, or `None` when it has no bin or the user turned it off.
pub(super) fn bin_capacity(path: &Path) -> Option<u64> {
    let (mut root, mut volume) = ([0_u16; 261], [0_u16; 64]);
    let mut drive_size = 0;
    // SAFETY: all texts and numbers live through the calls, and Windows ends the texts with a zero.
    unsafe {
        GetVolumePathNameW(&HSTRING::from(path), &mut root).ok()?;
        let root = PCWSTR(root.as_ptr());
        if GetDriveTypeW(root) != DRIVE_FIXED {
            return None;
        }
        GetDiskFreeSpaceExW(root, None, Some(&mut drive_size), None).ok()?;
        GetVolumeNameForVolumeMountPointW(root, &mut volume).ok()?;
    }
    let volume = String::from_utf16_lossy(&volume);
    let volume = volume.get(volume.find('{')?..=volume.find('}')?)?;
    let key = HSTRING::from(format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{volume}"));
    if setting(&key, w!("NukeOnDelete")) == Some(1) {
        return None;
    }
    // Before the first use there is no setting. Windows then takes a little more than 5% of the drive.
    Some(setting(&key, w!("MaxCapacity")).map_or(drive_size / 20, |megabytes| u64::from(megabytes) << 20))
}

/// Reads one number the user set in the bin's properties.
fn setting(key: &HSTRING, name: PCWSTR) -> Option<u32> {
    let (mut value, mut size) = (0_u32, size_of::<u32>() as u32);
    let place = std::ptr::from_mut(&mut value).cast();
    // SAFETY: `value` has room for the one number that is asked for, and `size` says so.
    let result =
        unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(place), Some(&mut size)) };
    result.is_ok().then_some(value)
}

/// Deletes everything in the Recycle Bin of `drive`, such as `C:\`, or of all drives, for good.
///
/// Ask the user first. This cannot be undone. An empty bin is not an error.
pub fn empty_recycle_bin(drive: Option<&Path>) -> Result<(), OperationError> {
    let job = Job::start(events::OPERATION_RUN);
    let root = HSTRING::from(drive.unwrap_or(Path::new("")));
    let result: Result<_, OperationError> = on_com_thread(|| {
        let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        // SAFETY: `root` and `info` live through the calls, and `info` has its size set.
        unsafe {
            SHQueryRecycleBinW(&root, &mut info)?;
            if info.i64NumItems > 0 {
                SHEmptyRecycleBinW(None, &root, SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND)?;
            }
        }
        Ok(u64::try_from(info.i64NumItems).ok())
    })
    .unwrap_or_else(|error| Err(error.into()));
    match result {
        Ok(count) => job.done(count),
        Err(reason) => job.failed(reason.code()),
    }
    result.map(|_| ())
}

/// Removes the small file in which Windows wrote where a restored item came from.
///
/// It is called `$I` beside the item's own `$R`, and Windows leaves it behind after a move.
pub(super) fn remove_note(in_bin: &Path) {
    let name = in_bin.file_name().and_then(OsStr::to_str).and_then(|name| name.strip_prefix("$R"));
    if let Some(rest) = name {
        // Harmless when it stays: Windows ignores a note without an item.
        let _ = fs::remove_file(in_bin.with_file_name(format!("$I{rest}")));
    }
}

/// Reads one deleted item, or `None` when Windows no longer knows where it came from.
fn read_item(item: &IShellItem) -> Option<BinItem> {
    let item: IShellItem2 = item.cast().ok()?;
    let in_bin = path_of(&item)?;
    // SAFETY for this function: the item is alive, and every key is a constant from Windows.
    let text = |key: &PROPERTYKEY| unsafe { item.GetString(key) }.ok().map(take_text);
    let time = |key: &PROPERTYKEY| unsafe { item.GetFileTime(key) }.ok().and_then(system_time);
    let name = text(&PKEY_FileName)?;
    let attributes = unsafe { item.GetUInt32(&PKEY_FileAttributes) }.unwrap_or(0);
    let is = |attribute: u32| attributes & attribute != 0;
    Some(BinItem {
        original: PathBuf::from(text(&DELETED_FROM)?).join(&name),
        in_bin,
        deleted: time(&DELETED_AT),
        item: Item {
            name: name.to_string_lossy().into_owned(),
            kind: if is(FILE_ATTRIBUTE_DIRECTORY.0) { ItemKind::Folder } else { ItemKind::File },
            size: unsafe { item.GetUInt64(&PKEY_Size) }.unwrap_or(0),
            modified: time(&PKEY_DateModified),
            hidden: is(FILE_ATTRIBUTE_HIDDEN.0),
            system: is(FILE_ATTRIBUTE_SYSTEM.0),
            cloud_only: false,
        },
    })
}

/// Windows counts 100 ns steps since 1601.
fn system_time(time: FILETIME) -> Option<SystemTime> {
    const UNIX_START: u64 = 116_444_736_000_000_000;
    let steps = u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    let steps = steps.checked_sub(UNIX_START)?;
    SystemTime::UNIX_EPOCH.checked_add(Duration::new(steps / 10_000_000, (steps % 10_000_000) as u32 * 100))
}

#[cfg(test)]
mod tests {
    use super::super::{
        Restore, Work, restore,
        tests::{Temp, done, reasons, run_all},
    };
    use super::*;

    /// Removes our one test file from the bin when the test fails halfway.
    struct Recycled(PathBuf);

    impl Recycled {
        /// Windows' small note beside the file, which says where it came from.
        fn note(&self) -> PathBuf {
            self.0.with_file_name(self.0.file_name().unwrap().to_str().unwrap().replacen("$R", "$I", 1))
        }
    }

    impl Drop for Recycled {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
            let _ = fs::remove_file(self.note());
        }
    }

    /// The only test that uses the Recycle Bin: one file made here, restored and then removed.
    #[test]
    fn a_recycled_file_is_listed_and_comes_back_without_replacing() {
        let temp = Temp::new();
        let file = temp.file("folder/recycled by a test.txt", "precious");
        // Larger than any bin, but it takes no room on the disk.
        let huge = temp.file("huge.bin", "");
        let sparse = std::process::Command::new("fsutil").args(["sparse", "setflag"]).arg(&huge).status().unwrap();
        assert!(sparse.success());
        fs::File::options().write(true).open(&huge).unwrap().set_len(8 << 40).unwrap();

        let outcomes = run_all(Work::Recycle(&[huge.clone(), file.clone()]));
        assert_eq!(reasons(&outcomes), [Some(OperationError::NoRecycleBin), None]);
        assert!(huge.exists());
        let in_bin = outcomes[1].now_at.clone().unwrap();
        let recycled = Recycled(in_bin.clone());
        assert!(recycled.note().exists());
        assert!(!file.exists());

        let mut listed = Vec::new();
        list_recycle_bin(&|| false, &mut |batch| listed.extend(batch.into_iter().filter(|item| item.in_bin == in_bin)))
            .unwrap();
        // The other items belong to the owner, so nothing here may print them.
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].original, file);
        assert_eq!(listed[0].item.name, "recycled by a test.txt");
        assert_eq!((listed[0].item.kind, listed[0].item.size), (ItemKind::File, 8));
        assert!(listed[0].deleted.unwrap().elapsed().unwrap() < Duration::from_secs(60));

        let back = [Restore { in_bin: in_bin.clone(), to: file.clone() }];
        fs::write(&file, "newer").unwrap();
        let refused = restore(&back, &|| false, &mut |_| {}).unwrap();
        assert_eq!(reasons(&refused), [Some(OperationError::AlreadyExists)]);
        assert_eq!(fs::read_to_string(&file).unwrap(), "newer");

        // Also when its folder is gone.
        fs::remove_dir_all(file.parent().unwrap()).unwrap();
        assert_eq!(restore(&back, &|| false, &mut |_| {}).unwrap(), [done(&file)]);
        assert_eq!(fs::read_to_string(&file).unwrap(), "precious");
        assert!(!in_bin.exists());
        assert!(!recycled.note().exists());
    }

    #[test]
    fn network_places_have_no_recycle_bin() {
        assert!(!has_recycle_bin(Path::new(r"\\no-such-server\share\a.txt")));
        assert!(has_recycle_bin(&std::env::temp_dir()));
    }
}
