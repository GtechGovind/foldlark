//! Hears that Windows wants to take a drive away, so that a handle we keep open on it does not stop that.

use std::{ffi::c_void, fs::File, os::windows::io::AsRawHandle, time::Duration};

use windows::{
    Win32::{
        Devices::DeviceAndDriverInstallation::{
            CM_NOTIFY_ACTION, CM_NOTIFY_ACTION_DEVICECUSTOMEVENT, CM_NOTIFY_ACTION_DEVICEQUERYREMOVE,
            CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER, CM_NOTIFY_FILTER_0, CM_NOTIFY_FILTER_0_1,
            CM_NOTIFY_FILTER_TYPE_DEVICEHANDLE, CM_Register_Notification, CM_Unregister_Notification, CR_SUCCESS,
            HCMNOTIFICATION,
        },
        Foundation::HANDLE,
    },
    core::GUID,
};

use crate::signal::Signal;

/// `GUID_IO_VOLUME_LOCK` of `ioevent.h`: a program locks the drive.
const GUID_IO_VOLUME_LOCK: GUID = GUID::from_u128(0x50708874_c9af_11d1_8fef_00a0c9a06d32);
/// Windows waits for our answer this long at most, and so does whoever ejects the drive.
const LET_GO: Duration = Duration::from_secs(2);

struct Talk {
    /// Set by Windows: the drive is about to go.
    asked: Signal,
    /// Set by us: the handle is closed.
    closed: Signal,
}

/// Watches over one open handle. Close the handle first and drop this afterwards.
pub struct Leaving {
    talk: Box<Talk>,
    notice: HCMNOTIFICATION,
}

// SAFETY: the registration may be ended from any thread, and `Talk` only has signals.
unsafe impl Send for Leaving {}

impl Leaving {
    /// `None` when Windows cannot tell, such as for a network folder.
    pub fn of(file: &File) -> Option<Self> {
        let talk = Box::new(Talk { asked: Signal::new().ok()?, closed: Signal::new().ok()? });
        let filter = CM_NOTIFY_FILTER {
            cbSize: size_of::<CM_NOTIFY_FILTER>() as u32,
            FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEHANDLE,
            u: CM_NOTIFY_FILTER_0 { DeviceHandle: CM_NOTIFY_FILTER_0_1 { hTarget: HANDLE(file.as_raw_handle()) } },
            ..Default::default()
        };
        let mut notice = HCMNOTIFICATION::default();
        let context = (&raw const *talk).cast::<c_void>();
        // SAFETY: the filter lives until the call returns. `talk` does not move, and `drop` ends the
        // registration before it is freed.
        let result = unsafe { CM_Register_Notification(&raw const filter, Some(context), Some(told), &raw mut notice) };
        (result == CR_SUCCESS).then_some(Self { talk, notice })
    }

    /// Is set when the handle must be closed.
    pub fn asked(&self) -> &Signal {
        &self.talk.asked
    }
}

impl Drop for Leaving {
    fn drop(&mut self) {
        // Lets a waiting `told` end, because the next call waits for it.
        self.talk.closed.set();
        // SAFETY: registered in `of`, and ended only here.
        unsafe { CM_Unregister_Notification(self.notice) };
    }
}

/// Windows calls this on a thread of its own.
unsafe extern "system" fn told(
    _: HCMNOTIFICATION,
    context: *const c_void,
    action: CM_NOTIFY_ACTION,
    data: *const CM_NOTIFY_EVENT_DATA,
    _: u32,
) -> u32 {
    // SAFETY: `context` is the `Talk` of a registration that has not ended.
    let talk = unsafe { &*context.cast::<Talk>() };
    // A disc drive or a mounted image is locked first. That is an event of its own.
    let is_lock = action == CM_NOTIFY_ACTION_DEVICECUSTOMEVENT
        // SAFETY: Windows passes the data of this kind of event.
        && unsafe { !data.is_null() && (*data).u.DeviceHandle.EventGuid == GUID_IO_VOLUME_LOCK };
    if action == CM_NOTIFY_ACTION_DEVICEQUERYREMOVE || is_lock {
        talk.asked.set();
        talk.closed.wait(LET_GO);
    }
    0
}
