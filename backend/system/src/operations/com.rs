//! The small amount of COM every job needs: a thread it may run on, and objects Windows can call.

use std::{
    ffi::c_void,
    io,
    ptr::NonNull,
    sync::atomic::{AtomicU32, Ordering},
    thread,
};

use windows::{
    Win32::{
        Foundation::{E_NOINTERFACE, E_NOTIMPL, E_POINTER, S_OK},
        System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize},
    },
    core::{ComObject, ComObjectInner, GUID, HRESULT, IUnknown, IUnknownImpl, Interface},
};

/// Runs `work` on a new COM apartment thread and waits for it. Fails when no thread can start.
pub(crate) fn on_com_thread<T: Send>(work: impl FnOnce() -> T + Send) -> io::Result<T> {
    thread::scope(|scope| start_com_thread(scope, work)?.join().map_err(|_| io::ErrorKind::Other.into()))
}

/// Starts `work` on a new COM apartment thread, for callers that listen while it runs.
pub(crate) fn start_com_thread<'scope, T: Send + 'scope>(
    scope: &'scope thread::Scope<'scope, '_>,
    work: impl FnOnce() -> T + Send + 'scope,
) -> io::Result<thread::ScopedJoinHandle<'scope, T>> {
    thread::Builder::new().name("windows-shell".into()).spawn_scoped(scope, move || {
        // SAFETY: a new thread has no apartment yet. It is closed below, after all COM use.
        let ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        let result = work();
        if ready.is_ok() {
            // SAFETY: balances the call above, and `work` has dropped its COM objects.
            unsafe { CoUninitialize() };
        }
        result
    })
}

/// A counted object with one COM interface, `I`.
///
/// The `implement` macro would write this, but it needs `windows-core` as a direct dependency.
#[repr(C)]
pub(super) struct Object<I: Interface, T> {
    /// Must stay first: Windows reads the function table through the object's address.
    table: *const I::Vtable,
    count: AtomicU32,
    pub(super) value: T,
}

impl<I: Interface, T> Object<I, T> {
    /// Moves `value` to the heap and returns the interface Windows calls.
    ///
    /// # Safety
    /// `table` must be made for exactly this `Object<I, T>` with offset 0.
    pub(super) unsafe fn create(table: &'static I::Vtable, value: T) -> I {
        let object = Box::new(Self { table, count: AtomicU32::new(1), value });
        // SAFETY: the object starts with its table and one count, which `I` now owns.
        unsafe { I::from_raw(Box::into_raw(object).cast()) }
    }
}

impl<I: Interface, T> IUnknownImpl for Object<I, T> {
    type Impl = T;

    fn get_impl(&self) -> &T {
        &self.value
    }

    fn get_impl_mut(&mut self) -> &mut T {
        &mut self.value
    }

    fn into_inner(self) -> T {
        self.value
    }

    unsafe fn QueryInterface(&self, iid: *const GUID, interface: *mut *mut c_void) -> HRESULT {
        if iid.is_null() || interface.is_null() {
            return E_POINTER;
        }
        // SAFETY: both pointers were checked, and COM promises that they are valid.
        unsafe {
            if *iid == I::IID || *iid == IUnknown::IID {
                self.AddRef();
                *interface = std::ptr::from_ref(self).cast_mut().cast();
                S_OK
            } else {
                *interface = std::ptr::null_mut();
                E_NOINTERFACE
            }
        }
    }

    fn AddRef(&self) -> u32 {
        self.count.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe fn Release(object: *mut Self) -> u32 {
        // SAFETY: the caller holds one count, so the object is still alive here.
        let left = unsafe { (*object).count.fetch_sub(1, Ordering::AcqRel) } - 1;
        if left == 0 {
            // SAFETY: that was the last count, and `create` made the object with Box.
            drop(unsafe { Box::from_raw(object) });
        }
        left
    }

    fn is_reference_count_one(&self) -> bool {
        self.count.load(Ordering::Acquire) == 1
    }

    unsafe fn GetTrustLevel(&self, _: *mut i32) -> HRESULT {
        E_NOTIMPL
    }

    fn to_object(&self) -> ComObject<T>
    where
        T: ComObjectInner<Outer = Self>,
    {
        self.AddRef();
        // SAFETY: every Object lives on the heap, and the count above belongs to the result.
        unsafe { ComObject::from_raw(NonNull::from(self)) }
    }
}
