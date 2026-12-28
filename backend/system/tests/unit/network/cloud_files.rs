//! With a cloud service of our own in a temporary folder. It counts how often Windows asks it for the content of a
//! file, which is what a download is.

use super::*;
use crate::{
    folders::{list_folder, test_folder::TestFolder},
    media::{ThumbnailCache, Wanted, load_picture, load_thumbnails, picture_facts},
    network::downloads,
};
use backend_core::operations::download::Download;
use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};
use windows::{
    Win32::Storage::{CloudFilters::*, FileSystem::FILE_BASIC_INFO},
    core::{GUID, HRESULT, PCWSTR},
};

static DOWNLOADS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn fetch(_: *const CF_CALLBACK_INFO, _: *const CF_CALLBACK_PARAMETERS) {
    DOWNLOADS.fetch_add(1, Ordering::Relaxed);
}

struct Service {
    folder: TestFolder,
    /// Without `\\?\`, as Windows wants it here.
    root: PathBuf,
    key: CF_CONNECTION_KEY,
}

impl Service {
    fn new(files: &[&str]) -> Self {
        let folder = TestFolder::new();
        let root = PathBuf::from(folder.0.to_string_lossy().trim_start_matches(r"\\?\"));
        let (name, version, id) = (HSTRING::from("folder tests"), HSTRING::from("1"), *b"test");
        let registration = CF_SYNC_REGISTRATION {
            StructSize: size_of::<CF_SYNC_REGISTRATION>() as u32,
            ProviderName: PCWSTR(name.as_ptr()),
            ProviderVersion: PCWSTR(version.as_ptr()),
            SyncRootIdentity: id.as_ptr().cast(),
            SyncRootIdentityLength: id.len() as u32,
            ProviderId: GUID::from_u128(0x6d2d_4f3a_51c8_4e0b_9a55_7b1f_0c62_9e13),
            ..Default::default()
        };
        let policies = CF_SYNC_POLICIES {
            StructSize: size_of::<CF_SYNC_POLICIES>() as u32,
            Hydration: CF_HYDRATION_POLICY { Primary: CF_HYDRATION_POLICY_FULL, ..Default::default() },
            Population: CF_POPULATION_POLICY { Primary: CF_POPULATION_POLICY_FULL, ..Default::default() },
            ..Default::default()
        };
        let calls = [
            CF_CALLBACK_REGISTRATION { Type: CF_CALLBACK_TYPE_FETCH_DATA, Callback: Some(fetch) },
            CF_CALLBACK_REGISTRATION { Type: CF_CALLBACK_TYPE_NONE, Callback: None },
        ];
        let path = HSTRING::from(root.as_path());
        // SAFETY: all values live until their calls return, and the table is a constant of this function's caller.
        let key = unsafe {
            let flags = CF_REGISTER_FLAG_DISABLE_ON_DEMAND_POPULATION_ON_ROOT;
            CfRegisterSyncRoot(&path, &registration, &policies, flags).unwrap();
            CfConnectSyncRoot(&path, calls.as_ptr(), None, CF_CONNECT_FLAG_NONE).unwrap()
        };
        for file in files {
            let name = HSTRING::from(*file);
            let mut placeholder = [CF_PLACEHOLDER_CREATE_INFO {
                RelativeFileName: PCWSTR(name.as_ptr()),
                FsMetadata: CF_FS_METADATA {
                    BasicInfo: FILE_BASIC_INFO { FileAttributes: 0x80, ..Default::default() },
                    FileSize: 5000,
                },
                FileIdentity: id.as_ptr().cast(),
                FileIdentityLength: id.len() as u32,
                Flags: CF_PLACEHOLDER_CREATE_FLAG_MARK_IN_SYNC,
                Result: HRESULT(0),
                CreateUsn: 0,
            }];
            // SAFETY: as above.
            unsafe { CfCreatePlaceholders(&path, &mut placeholder, CF_CREATE_FLAG_NONE, None) }.unwrap();
        }
        Self { folder, root, key }
    }

    fn states(&self, names: &[&str]) -> Vec<CloudState> {
        let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        let mut states = Vec::new();
        cloud_states(&self.root, &names, &|| false, &mut |_, state| states.push(state)).unwrap();
        states
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        // SAFETY: undoes what `new` did, once.
        unsafe {
            let _ = CfDisconnectSyncRoot(self.key);
            let _ = CfUnregisterSyncRoot(&HSTRING::from(self.root.as_path()));
        }
    }
}

#[test]
fn states_and_wishes_work_without_downloading_anything() {
    let service = Service::new(&["a.jpg", "b.docx", "c.mp4"]);
    fs::write(service.folder.0.join("here.txt"), "here").unwrap();
    assert!(is_cloud_folder(&service.root));
    assert!(!is_cloud_folder(&std::env::temp_dir()));

    let mut items = Vec::new();
    list_folder(&service.root, &|| false, &mut |more| items.extend(more)).unwrap();
    items.sort_by(|one, other| one.name.cmp(&other.name));
    assert_eq!(items.iter().map(|item| item.cloud_only).collect::<Vec<_>>(), [true, true, true, false]);
    assert_eq!(items[0].size, 5000);
    use CloudState::{OnThisPc, OnlineOnly, Syncing};
    assert_eq!(service.states(&["a.jpg", "here.txt", "gone.txt"]), [OnlineOnly, OnThisPc]);

    // What a copy would download, and a move within the same folder does not.
    let all = [service.root.join("a.jpg"), service.root.join("c.mp4"), service.root.join("here.txt")];
    let away = std::env::temp_dir();
    let known = Download { files: 2, bytes: 10_000, is_partial: false };
    assert_eq!(downloads(&all, None, &|| false), known);
    assert_eq!(downloads(&all, Some(&away), &|| false), known);
    assert_eq!(downloads(&all, Some(&service.root), &|| false), Download::default());
    assert_eq!(downloads(std::slice::from_ref(&service.root), None, &|| false).files, 3);
    // Stopped before it knew, so it must not say that it is little.
    assert!(downloads(&all, None, &|| true).is_partial);
    assert_eq!(downloads(&[away.join("no such file")], None, &|| false), Download::default());

    // Many at once. This service does nothing about it, so they stay on their way.
    for name in ["a.jpg", "b.docx"] {
        keep(&service.root.join(name), Keep::OnThisPc).unwrap();
    }
    assert_eq!(service.states(&["a.jpg", "b.docx", "c.mp4"]), [Syncing, Syncing, OnlineOnly]);
    keep(&service.root.join("a.jpg"), Keep::Online).unwrap();
    assert_eq!(service.states(&["a.jpg"]), [OnlineOnly]);

    // What thumbnails, the preview, the search and the sizes do with each file.
    for name in ["a.jpg", "b.docx", "c.mp4"] {
        assert!(crate::media::PreviewFile::open(&service.root.join(name)).is_err());
    }
    let files =
        ["a.jpg", "b.docx", "c.mp4"].map(|name| Wanted { path: service.root.join(name), size: 5000, modified: None });
    let saved = TestFolder::new();
    let cache = ThumbnailCache::open(&saved.0, 1 << 20).unwrap();
    load_thumbnails(&files, 64, &cache, &|| false, &mut |batch| {
        assert!(batch.iter().all(|thumbnail| thumbnail.result.is_err()));
    });
    for file in &files {
        assert!(load_picture(&file.path, 64, &|| false).is_err());
        assert!(picture_facts(&file.path).is_err());
    }
    assert_eq!(crate::folders::read_entries(&service.root).unwrap().len(), 4);
    assert_eq!(DOWNLOADS.load(Ordering::Relaxed), 0);
    assert!(keep(&std::env::temp_dir().join("no such file"), Keep::Online).is_err());
}

#[test]
fn what_services_and_attributes_say_is_understood() {
    use CloudState::*;
    let states = [1, 2, 3, 4, 5, 6, 7, 8, 10].map(|state| of_service(state).unwrap());
    assert_eq!(states, [OnlineOnly, OnThisPc, AlwaysKept, Syncing, Syncing, Syncing, Failed, Failed, Syncing]);
    assert_eq!((of_service(0), of_service(9), of_service(99)), (None, None, None));
    assert_eq!(told_by_attributes(FILE_ATTRIBUTE_PINNED), AlwaysKept);
    assert_eq!(told_by_attributes(FILE_FLAGS_AND_ATTRIBUTES(0x80)), OnThisPc);
}
