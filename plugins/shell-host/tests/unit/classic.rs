//! An add-on of our own, without anything in the registry.

use super::*;
use crate::test_files::Temp;
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};
use windows::{
    Win32::{
        Foundation::E_FAIL,
        System::Com::IDataObject,
        UI::{
            Shell::{
                CMINVOKECOMMANDINFO, Common::ITEMIDLIST, DragQueryFileW, HDROP, IContextMenu_Impl, IShellExtInit_Impl,
            },
            WindowsAndMessaging::{InsertMenuW, MF_BYPOSITION, MF_STRING},
        },
    },
    core::{HRESULT, PSTR, Ref, Result, implement, w},
};

#[implement(IShellExtInit, IContextMenu)]
struct Fake {
    files: Arc<AtomicU32>,
    ran: Arc<AtomicU32>,
}

impl IShellExtInit_Impl for Fake_Impl {
    fn Initialize(&self, folder: *const ITEMIDLIST, data: Ref<IDataObject>, _: HKEY) -> Result<()> {
        use windows::Win32::System::{
            Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL},
            Ole::CF_HDROP,
        };
        assert!(!folder.is_null());
        let format = FORMATETC {
            cfFormat: CF_HDROP.0,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        if let Some(data) = data.as_ref() {
            let count = unsafe {
                let mut medium = data.GetData(&format)?;
                let count = DragQueryFileW(HDROP(medium.u.hGlobal.0), u32::MAX, None);
                windows::Win32::System::Ole::ReleaseStgMedium(&mut medium);
                count
            };
            self.files.store(count, Ordering::Relaxed);
        }
        Ok(())
    }
}

impl IContextMenu_Impl for Fake_Impl {
    fn QueryContextMenu(&self, menu: HMENU, at: u32, first: u32, _: u32, _: u32) -> HRESULT {
        unsafe {
            InsertMenuW(menu, at, MF_BYPOSITION | MF_STRING, first as usize, w!("Fake &one")).unwrap();
            InsertMenuW(menu, at + 1, MF_BYPOSITION | MF_STRING, first as usize + 1, w!("Fake two")).unwrap();
        }
        HRESULT(2)
    }

    fn InvokeCommand(&self, info: *const CMINVOKECOMMANDINFO) -> Result<()> {
        let number = unsafe { (*info).lpVerb.0 as u32 };
        self.ran.store(number + 1, Ordering::Relaxed);
        if number == 0 { Err(E_FAIL.into()) } else { Ok(()) }
    }

    fn GetCommandString(&self, _: usize, _: u32, _: *const u32, _: PSTR, _: u32) -> Result<()> {
        Err(E_FAIL.into())
    }
}

#[test]
fn an_add_on_gets_the_files_and_the_choice() {
    let folder = Temp::new();
    let target =
        Target { folder: folder.0.clone(), items: vec![folder.file("a.txt"), folder.file("b.txt")], is_drop: false };
    crate::threads::wait_for(move || {
        let (files, ran) = <(Arc<AtomicU32>, Arc<AtomicU32>)>::default();
        let object: IUnknown = Fake { files: files.clone(), ran: ran.clone() }.into();
        let filled = Filled::by(&object, "*", &Files::of(&target).unwrap()).unwrap();
        assert_eq!(files.load(Ordering::Relaxed), 2);
        let entries = filled.entries("{x}");
        let labels: Vec<_> = entries.iter().map(|entry| entry.label.as_str()).collect();
        assert_eq!(labels, ["Fake one", "Fake two"]);

        let run = |label: &str| {
            let Choice::Classic { number, .. } = entries::find(&entries, 0, label).unwrap().choice else { panic!() };
            filled.run(number, &target, Owner::new().unwrap().0)
        };
        assert_eq!(run("Fake two"), Ok(()));
        assert_eq!(ran.load(Ordering::Relaxed), 2);
        assert_eq!(run("Fake one"), Err("failed"));
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_missing_add_on_is_an_error() {
    let folder = Temp::new();
    let target = Target { folder: folder.0.clone(), items: Vec::new(), is_drop: false };
    crate::threads::wait_for(move || {
        let files = Files::of(&target).unwrap();
        let class = GUID::from_u128(0x7f3a_0000_0000_0000_0000_0000_0000_0001);
        assert_eq!(entries(&class, "*", &files), Err("no_add_on"));
        assert_eq!(run(&braces(&class), &target, 1, "x"), Err("no_add_on"));
        assert_eq!(run("rubbish", &target, 1, "x"), Err("no_add_on"));
        Ok(())
    })
    .unwrap();
}
