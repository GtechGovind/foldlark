//! The commands of a cloud service, made by a class of our own. Only this test program knows the class.

use std::{
    cell::Cell,
    ffi::c_void,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

use windows::{
    Win32::{
        Foundation::{E_FAIL, E_NOTIMPL, S_FALSE, S_OK},
        System::Com::{
            CLSCTX_INPROC_SERVER, CoRegisterClassObject, CoRevokeClassObject, IBindCtx, IClassFactory,
            IClassFactory_Impl, REGCLS_MULTIPLEUSE,
        },
        UI::Shell::{
            ECF_DEFAULT, ECS_ENABLED, IEnumExplorerCommand, IEnumExplorerCommand_Impl, IExplorerCommand_Impl, SHStrDupW,
        },
    },
    core::{BOOL, HRESULT, HSTRING, IUnknown, Interface, Ref, Result, implement},
};

use super::*;
use crate::test_files::Temp;

const NAMES: [&str; 3] = ["Copy a &share link", "Version history", "Not for these files"];

/// The list itself, or one command in it.
#[implement(IExplorerCommand)]
struct Service {
    at: Option<usize>,
    ran: Arc<AtomicU32>,
}

impl IExplorerCommand_Impl for Service_Impl {
    fn GetTitle(&self, files: Ref<IShellItemArray>) -> Result<PWSTR> {
        assert_eq!(unsafe { files.ok()?.GetCount() }?, 1);
        unsafe { SHStrDupW(&HSTRING::from(self.at.map_or("Drive", |at| NAMES[at]))) }
    }

    fn GetIcon(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetToolTip(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Err(E_NOTIMPL.into())
    }

    fn GetState(&self, _: Ref<IShellItemArray>, _: BOOL) -> Result<u32> {
        Ok(if self.at == Some(2) { ECS_HIDDEN.0 } else { ECS_ENABLED.0 } as u32)
    }

    fn Invoke(&self, _: Ref<IShellItemArray>, _: Ref<IBindCtx>) -> Result<()> {
        self.ran.fetch_add(self.at.map_or(100, |at| at as u32 + 1), Ordering::Relaxed);
        Ok(())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(if self.at.is_none() { ECF_HASSUBCOMMANDS.0 } else { ECF_DEFAULT.0 } as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Ok(List { next: Cell::new(0), ran: self.ran.clone() }.into())
    }
}

#[implement(IEnumExplorerCommand)]
struct List {
    next: Cell<usize>,
    ran: Arc<AtomicU32>,
}

impl IEnumExplorerCommand_Impl for List_Impl {
    fn Next(&self, count: u32, commands: *mut Option<IExplorerCommand>, _: *mut u32) -> HRESULT {
        assert_eq!(count, 1);
        let at = self.next.replace(self.next.get() + 1);
        if at >= NAMES.len() {
            return S_FALSE;
        }
        unsafe { commands.write(Some(Service { at: Some(at), ran: self.ran.clone() }.into())) };
        S_OK
    }

    fn Skip(&self, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Reset(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Clone(&self) -> Result<IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(IClassFactory)]
struct Maker(Arc<AtomicU32>);

impl IClassFactory_Impl for Maker_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, id: *const GUID, object: *mut *mut c_void) -> Result<()> {
        if !outer.is_null() {
            return Err(E_FAIL.into());
        }
        let command: IExplorerCommand = Service { at: None, ran: self.0.clone() }.into();
        unsafe { command.query(id, object) }.ok()
    }

    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

#[test]
fn the_share_link_and_the_versions_of_a_service_are_listed_and_run() {
    let class = GUID::from_u128(0x5f0f_0c1d_0000_4000_8000_0000_0000_0042);
    let folder = Temp::new();
    let target = Target { folder: folder.0.clone(), items: vec![folder.file("a.txt")], is_drop: false };
    crate::threads::wait_for(move || {
        let ran = Arc::new(AtomicU32::new(0));
        let maker: IClassFactory = Maker(ran.clone()).into();
        let known = unsafe { CoRegisterClassObject(&class, &maker, CLSCTX_INPROC_SERVER, REGCLS_MULTIPLEUSE) }.unwrap();
        let entries = entries(&class, &Files::of(&target).unwrap()).unwrap();
        assert_eq!(entries[0].label, "Drive");
        let below = &entries[0].below;
        let labels: Vec<_> = below.iter().map(|entry| entry.label.as_str()).collect();
        assert_eq!(labels, ["Copy a share link", "Version history"], "a hidden one is left out");
        let choose = |entry: &Entry, label: &str| {
            let Choice::Command { class, way, .. } = &entry.choice else { panic!("{entry:?}") };
            run(class, &target, way, label)
        };
        assert_eq!(choose(&below[1], "Version history"), Ok(()));
        assert_eq!(ran.load(Ordering::Relaxed), 2);
        assert_eq!(choose(&below[0], "Copy a share link"), Ok(()));
        assert_eq!(ran.load(Ordering::Relaxed), 3);
        assert_eq!(choose(&below[0], "Version history"), Err("changed"));
        assert_eq!(ran.load(Ordering::Relaxed), 3);
        unsafe { CoRevokeClassObject(known) }.unwrap();
        Ok(())
    })
    .unwrap();
}
