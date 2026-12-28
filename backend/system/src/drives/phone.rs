//! Phones and cameras that have no drive letter. Windows talks to them, and here they are only read.

use std::path::Path;

use backend_core::items::Taken;
use windows::{
    Win32::{
        Devices::PortableDevices::*,
        Foundation::{GENERIC_READ, PROPERTYKEY, S_OK},
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IStream, STGM_READ},
            Variant::VT_DATE,
        },
    },
    core::{HSTRING, PCWSTR, PWSTR, Result},
};

use crate::{media::use_com, operations::take_text};

/// Days from the 30th of December 1899, where Windows counts from here, to 1970.
const DAYS_BEFORE_1970: f64 = 25_569.;
const DAY: f64 = 86_400.;
/// Memory cards and USB sticks are here too, although they have a letter.
const DRIVES: &str = "wpdbusenum";
const TOGETHER: usize = 64;
/// Used when the device does not say how much it likes to give at once.
const CHUNK: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phone {
    /// How Windows finds it again.
    pub id: String,
    /// As its owner named it.
    pub name: String,
}

/// Something on a phone. Its `id` holds until the phone is taken out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PhoneItem {
    pub id: String,
    pub name: String,
    pub is_folder: bool,
    pub size: u64,
    /// When it was made, on the phone's own clock.
    pub taken: Option<Taken>,
}

/// The phones and cameras that are connected now.
pub fn list_phones() -> Result<Vec<Phone>> {
    use_com();
    // SAFETY: COM is ready. `ids` has the room that Windows is told, and each text goes to `take_text`, which
    // frees it. `name` has the room that `length` says.
    unsafe {
        let manager: IPortableDeviceManager = CoCreateInstance(&PortableDeviceManager, None, CLSCTX_INPROC_SERVER)?;
        manager.RefreshDeviceList()?;
        let mut count = 0;
        manager.GetDevices(std::ptr::null_mut(), &mut count)?;
        let mut ids = vec![PWSTR::null(); count as usize];
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        manager.GetDevices(ids.as_mut_ptr(), &mut count)?;
        let ids = ids.into_iter().map(|id| take_text(id).to_string_lossy().into_owned());
        let phones = ids.filter(|id| !id.is_empty() && !id.to_lowercase().contains(DRIVES)).map(|id| {
            let device = HSTRING::from(id.as_str());
            let mut name = [0_u16; 256];
            let mut length = name.len() as u32;
            let mut found = manager.GetDeviceFriendlyName(&device, PWSTR(name.as_mut_ptr()), &mut length);
            if found.is_err() {
                length = name.len() as u32;
                found = manager.GetDeviceDescription(&device, PWSTR(name.as_mut_ptr()), &mut length);
            }
            let end = name.iter().position(|unit| *unit == 0).filter(|_| found.is_ok()).unwrap_or(0);
            Phone { id, name: String::from_utf16_lossy(&name[..end]) }
        });
        Ok(phones.collect())
    }
}

/// A phone that is being read. Use it on any thread, one at a time.
pub struct OpenPhone {
    device: IPortableDevice,
    content: IPortableDeviceContent,
    properties: IPortableDeviceProperties,
    resources: IPortableDeviceResources,
    wanted: IPortableDeviceKeyCollection,
}

impl OpenPhone {
    pub fn open(id: &str) -> Result<Self> {
        use_com();
        // SAFETY: COM is ready, and all texts and keys live through the calls.
        unsafe {
            let client: IPortableDeviceValues = CoCreateInstance(&PortableDeviceValues, None, CLSCTX_INPROC_SERVER)?;
            client.SetStringValue(&WPD_CLIENT_NAME, &HSTRING::from("Foldlark"))?;
            client.SetUnsignedIntegerValue(&WPD_CLIENT_MAJOR_VERSION, 1)?;
            client.SetUnsignedIntegerValue(&WPD_CLIENT_MINOR_VERSION, 0)?;
            client.SetUnsignedIntegerValue(&WPD_CLIENT_REVISION, 0)?;
            // Nothing on the phone can be changed this way, not even by a mistake.
            client.SetUnsignedIntegerValue(&WPD_CLIENT_DESIRED_ACCESS, GENERIC_READ.0)?;
            let device: IPortableDevice = CoCreateInstance(&PortableDeviceFTM, None, CLSCTX_INPROC_SERVER)?;
            device.Open(&HSTRING::from(id), &client)?;
            let content = device.Content()?;
            let (properties, resources) = (content.Properties()?, content.Transfer()?);
            let wanted: IPortableDeviceKeyCollection =
                CoCreateInstance(&PortableDeviceKeyCollection, None, CLSCTX_INPROC_SERVER)?;
            for key in [
                WPD_OBJECT_ORIGINAL_FILE_NAME,
                WPD_OBJECT_NAME,
                WPD_OBJECT_CONTENT_TYPE,
                WPD_OBJECT_SIZE,
                WPD_OBJECT_DATE_AUTHORED,
                WPD_OBJECT_DATE_CREATED,
                WPD_OBJECT_DATE_MODIFIED,
            ] {
                wanted.Add(&key)?;
            }
            Ok(Self { device, content, properties, resources, wanted })
        }
    }

    /// Gives what is directly inside a folder, or inside the phone itself. A locked phone is empty.
    ///
    /// Asking takes a phone some time for each item, so they come one by one.
    pub fn inside(
        &self,
        folder: Option<&str>,
        stopped: &dyn Fn() -> bool,
        on_item: &mut dyn FnMut(PhoneItem),
    ) -> Result<()> {
        let folder = folder.map(HSTRING::from);
        let folder = folder.as_ref().map_or(WPD_DEVICE_OBJECT_ID, |folder| PCWSTR(folder.as_ptr()));
        // SAFETY: `folder` lives through the call. Windows fills as many texts as it says, and `take_text` frees them.
        unsafe {
            let list = self.content.EnumObjects(0, folder, None)?;
            loop {
                let mut ids = [PWSTR::null(); TOGETHER];
                let mut count = 0;
                let more = list.Next(&mut ids, &mut count);
                more.ok()?;
                let ids: Vec<_> = ids.into_iter().take(count as usize).map(take_text).collect();
                for id in ids {
                    if stopped() {
                        return Ok(());
                    }
                    // One that cannot be asked is left out: it may have gone just now.
                    if let Ok(item) = self.look(id.to_string_lossy().into_owned()) {
                        on_item(item);
                    }
                }
                if more != S_OK || count == 0 {
                    return Ok(());
                }
            }
        }
    }

    fn look(&self, id: String) -> Result<PhoneItem> {
        // SAFETY: the texts and keys live through the calls, and `take_text` frees what Windows returns.
        unsafe {
            let values = self.properties.GetValues(&HSTRING::from(id.as_str()), &self.wanted)?;
            let text = |key| {
                let text = take_text(values.GetStringValue(key).ok()?).to_string_lossy().into_owned();
                (!text.is_empty()).then_some(text)
            };
            let kind = values.GetGuidValue(&WPD_OBJECT_CONTENT_TYPE).unwrap_or_default();
            let is_folder = [WPD_CONTENT_TYPE_FOLDER, WPD_CONTENT_TYPE_FUNCTIONAL_OBJECT].contains(&kind);
            let date = |key: &PROPERTYKEY| {
                let value = values.GetValue(key).ok()?;
                let inner = &value.Anonymous.Anonymous;
                (inner.vt == VT_DATE).then(|| taken_of(inner.Anonymous.date))?
            };
            Ok(PhoneItem {
                name: text(&WPD_OBJECT_ORIGINAL_FILE_NAME).or_else(|| text(&WPD_OBJECT_NAME)).unwrap_or_default(),
                is_folder,
                size: values.GetUnsignedLargeIntegerValue(&WPD_OBJECT_SIZE).unwrap_or(0),
                taken: [WPD_OBJECT_DATE_AUTHORED, WPD_OBJECT_DATE_CREATED, WPD_OBJECT_DATE_MODIFIED]
                    .iter()
                    .find_map(date),
                id,
            })
        }
    }

    /// Gives the content of a file part by part, until `on_part` returns false. False when that ended it.
    pub fn read(&self, id: &str, on_part: &mut dyn FnMut(&[u8]) -> bool) -> Result<bool> {
        let (mut best, mut stream) = (0, None::<IStream>);
        // SAFETY: the text and both places for the answer live through the call.
        unsafe {
            self.resources.GetStream(&HSTRING::from(id), &WPD_RESOURCE_DEFAULT, STGM_READ.0, &mut best, &mut stream)?;
        }
        let stream = stream.ok_or_else(windows::core::Error::empty)?;
        let mut part = vec![0_u8; if best == 0 { CHUNK } else { (best as usize).clamp(4096, 4 << 20) }];
        loop {
            let mut length = 0;
            // SAFETY: `part` has the room that Windows is told.
            unsafe { stream.Read(part.as_mut_ptr().cast(), part.len() as u32, Some(&mut length)) }.ok()?;
            if length == 0 {
                return Ok(true);
            }
            if !on_part(&part[..(length as usize).min(part.len())]) {
                return Ok(false);
            }
        }
    }
}

impl Drop for OpenPhone {
    fn drop(&mut self) {
        // SAFETY: nobody uses it after this. A phone that is gone needs no closing.
        let _ = unsafe { self.device.Close() };
    }
}

/// Windows counts days here, with the time as a part of a day.
fn taken_of(days: f64) -> Option<Taken> {
    let seconds = ((days - DAYS_BEFORE_1970) * DAY).round();
    // Before this no phone had a camera. Devices write zero when they do not know.
    (seconds.is_finite() && (473_385_600. ..4_102_444_800.).contains(&seconds)).then_some(seconds as Taken)
}

/// Whether a drive is a memory card of a camera: they all have this folder.
pub fn has_camera_folder(root: &Path) -> bool {
    root.join("DCIM").is_dir()
}

#[cfg(test)]
#[path = "../../tests/unit/drives/phone.rs"]
mod tests;
