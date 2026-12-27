//! What other programs see of a folder that our app shows: enough to select items in it.

use std::{
    ffi::c_void,
    path::{Path, PathBuf},
    sync::mpsc::Sender,
};

use windows::{
    Win32::{
        Foundation::{E_NOTIMPL, HWND, LPARAM, RECT, SHANDLE_PTR, VARIANT_BOOL},
        System::{
            Com::{
                CoTaskMemFree, DISPATCH_FLAGS, DISPPARAMS, EXCEPINFO, IDispatch, IDispatch_Impl, IServiceProvider,
                IServiceProvider_Impl, ITypeInfo,
            },
            Ole::IOleWindow_Impl,
            Variant::{InitVariantFromBuffer, VARIANT},
        },
        UI::{
            Controls::LPFNSVADDPROPSHEETPAGE,
            Shell::{
                _SVGIO, Common::ITEMIDLIST, FOLDERSETTINGS, ILCombine, ILFree, ILGetSize, IShellBrowser, IShellView,
                IShellView_Impl, IWebBrowser_Impl, IWebBrowserApp, IWebBrowserApp_Impl, SHGetNameFromIDList,
                SHParseDisplayName, SIGDN_FILESYSPATH, SVSI_SELECT,
            },
            WindowsAndMessaging::MSG,
        },
    },
    core::{
        BOOL, BSTR, Error, GUID, HRESULT, HSTRING, IUnknown, IUnknownImpl, Interface, PCWSTR, Ref, Result, implement,
    },
};

use crate::operations::shell_path;

/// What other programs see of the folder. They can ask for its window and select items, and nothing else.
#[implement(IWebBrowserApp, IServiceProvider, IShellView)]
pub struct Shown {
    pub window: HWND,
    pub folder: Folder,
    pub items: Sender<PathBuf>,
}

fn no<T>() -> Result<T> {
    Err(E_NOTIMPL.into())
}

impl IServiceProvider_Impl for Shown_Impl {
    fn QueryService(&self, _: *const GUID, wanted: *const GUID, found: *mut *mut c_void) -> Result<()> {
        // Whatever the service is called, this object is all there is.
        let this: IUnknown = self.to_interface();
        // SAFETY: the caller gives both pointers.
        unsafe { this.query(wanted, found) }.ok()
    }
}

impl IOleWindow_Impl for Shown_Impl {
    fn GetWindow(&self) -> Result<HWND> {
        Ok(self.window)
    }

    fn ContextSensitiveHelp(&self, _: BOOL) -> Result<()> {
        no()
    }
}

impl IDispatch_Impl for Shown_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }

    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
        no()
    }

    fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> {
        no()
    }

    fn Invoke(
        &self,
        _: i32,
        _: *const GUID,
        _: u32,
        _: DISPATCH_FLAGS,
        _: *const DISPPARAMS,
        _: *mut VARIANT,
        _: *mut EXCEPINFO,
        _: *mut u32,
    ) -> Result<()> {
        no()
    }
}

impl IWebBrowser_Impl for Shown_Impl {
    fn GoBack(&self) -> Result<()> {
        no()
    }
    fn GoForward(&self) -> Result<()> {
        no()
    }
    fn GoHome(&self) -> Result<()> {
        no()
    }
    fn GoSearch(&self) -> Result<()> {
        no()
    }
    fn Navigate(
        &self,
        _: &BSTR,
        _: *const VARIANT,
        _: *const VARIANT,
        _: *const VARIANT,
        _: *const VARIANT,
    ) -> Result<()> {
        no()
    }
    fn Refresh(&self) -> Result<()> {
        no()
    }
    fn Refresh2(&self, _: *const VARIANT) -> Result<()> {
        no()
    }
    fn Stop(&self) -> Result<()> {
        no()
    }
    fn Application(&self) -> Result<IDispatch> {
        no()
    }
    fn Parent(&self) -> Result<IDispatch> {
        no()
    }
    fn Container(&self) -> Result<IDispatch> {
        no()
    }
    fn Document(&self) -> Result<IDispatch> {
        no()
    }
    fn TopLevelContainer(&self) -> Result<VARIANT_BOOL> {
        no()
    }
    fn Type(&self) -> Result<BSTR> {
        no()
    }
    fn Left(&self) -> Result<i32> {
        no()
    }
    fn SetLeft(&self, _: i32) -> Result<()> {
        no()
    }
    fn Top(&self) -> Result<i32> {
        no()
    }
    fn SetTop(&self, _: i32) -> Result<()> {
        no()
    }
    fn Width(&self) -> Result<i32> {
        no()
    }
    fn SetWidth(&self, _: i32) -> Result<()> {
        no()
    }
    fn Height(&self) -> Result<i32> {
        no()
    }
    fn SetHeight(&self, _: i32) -> Result<()> {
        no()
    }
    fn LocationName(&self) -> Result<BSTR> {
        no()
    }
    fn LocationURL(&self) -> Result<BSTR> {
        no()
    }
    fn Busy(&self) -> Result<VARIANT_BOOL> {
        no()
    }
}

impl IWebBrowserApp_Impl for Shown_Impl {
    fn Quit(&self) -> Result<()> {
        no()
    }
    fn ClientToWindow(&self, _: *mut i32, _: *mut i32) -> Result<()> {
        no()
    }
    fn PutProperty(&self, _: &BSTR, _: &VARIANT) -> Result<()> {
        no()
    }
    fn GetProperty(&self, _: &BSTR) -> Result<VARIANT> {
        no()
    }
    fn Name(&self) -> Result<BSTR> {
        no()
    }
    fn HWND(&self) -> Result<SHANDLE_PTR> {
        Ok(SHANDLE_PTR(self.window.0 as isize))
    }
    fn FullName(&self) -> Result<BSTR> {
        no()
    }
    fn Path(&self) -> Result<BSTR> {
        no()
    }
    fn Visible(&self) -> Result<VARIANT_BOOL> {
        Ok(true.into())
    }
    fn SetVisible(&self, _: VARIANT_BOOL) -> Result<()> {
        no()
    }
    fn StatusBar(&self) -> Result<VARIANT_BOOL> {
        no()
    }
    fn SetStatusBar(&self, _: VARIANT_BOOL) -> Result<()> {
        no()
    }
    fn StatusText(&self) -> Result<BSTR> {
        no()
    }
    fn SetStatusText(&self, _: &BSTR) -> Result<()> {
        no()
    }
    fn ToolBar(&self) -> Result<i32> {
        no()
    }
    fn SetToolBar(&self, _: i32) -> Result<()> {
        no()
    }
    fn MenuBar(&self) -> Result<VARIANT_BOOL> {
        no()
    }
    fn SetMenuBar(&self, _: VARIANT_BOOL) -> Result<()> {
        no()
    }
    fn FullScreen(&self) -> Result<VARIANT_BOOL> {
        no()
    }
    fn SetFullScreen(&self, _: VARIANT_BOOL) -> Result<()> {
        no()
    }
}

impl IShellView_Impl for Shown_Impl {
    fn TranslateAccelerator(&self, _: *const MSG) -> HRESULT {
        E_NOTIMPL
    }
    fn EnableModeless(&self, _: BOOL) -> Result<()> {
        no()
    }
    fn UIActivate(&self, _: u32) -> Result<()> {
        no()
    }
    fn Refresh(&self) -> Result<()> {
        no()
    }
    fn CreateViewWindow(
        &self,
        _: Ref<IShellView>,
        _: *const FOLDERSETTINGS,
        _: Ref<IShellBrowser>,
        _: *const RECT,
    ) -> Result<HWND> {
        no()
    }
    fn DestroyViewWindow(&self) -> Result<()> {
        no()
    }
    fn GetCurrentInfo(&self) -> Result<FOLDERSETTINGS> {
        no()
    }
    fn AddPropertySheetPages(&self, _: u32, _: LPFNSVADDPROPSHEETPAGE, _: LPARAM) -> Result<()> {
        no()
    }
    fn SaveViewState(&self) -> Result<()> {
        no()
    }
    fn SelectItem(&self, item: *const ITEMIDLIST, how: u32) -> Result<()> {
        // Without an item, or without this bit, something else is wanted, such as selecting nothing.
        if !item.is_null() && how & SVSI_SELECT.0 as u32 != 0 {
            // SAFETY: Windows made a copy of the list for this call.
            let _ = self.items.send(unsafe { self.folder.item(item) }?);
        }
        Ok(())
    }
    fn GetItemObject(&self, _: &_SVGIO, _: *const GUID, _: *mut *mut core::ffi::c_void) -> Result<()> {
        no()
    }
}

/// A folder as Windows names it.
pub struct Folder(pub *mut ITEMIDLIST);

impl Folder {
    pub fn new(path: &Path) -> Result<Self> {
        let path = shell_path(path).map_err(|_| Error::empty())?;
        let mut list = std::ptr::null_mut();
        // SAFETY: the name and `list` outlive the call.
        unsafe { SHParseDisplayName(&HSTRING::from(path.as_path()), None, &mut list, 0, None) }?;
        Ok(Self(list))
    }

    /// The same as a value of the kind that the list of windows takes.
    pub fn value(&self) -> Result<VARIANT> {
        // SAFETY: the list is valid and as long as it says.
        unsafe { InitVariantFromBuffer(self.0.cast(), ILGetSize(Some(self.0))) }
    }

    /// The path of an item in this folder.
    ///
    /// # Safety
    /// `item` must be a valid list.
    unsafe fn item(&self, item: *const ITEMIDLIST) -> Result<PathBuf> {
        // SAFETY: both lists are valid, and what Windows gives is freed once.
        unsafe {
            let whole = Self(ILCombine(Some(self.0), Some(item)));
            let name = SHGetNameFromIDList(whole.0, SIGDN_FILESYSPATH)?;
            let path = name.to_hstring().to_os_string().into();
            CoTaskMemFree(Some(name.0.cast()));
            Ok(path)
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // SAFETY: Windows gave the list to us, and nobody else has it.
        unsafe { ILFree(Some(self.0)) };
    }
}
