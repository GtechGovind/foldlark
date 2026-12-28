//! Reads and changes values below one key of the registry.
//!
//! The key is given by whoever uses it, so tests work below a key of their own.

use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR},
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, REG_NOTIFY_CHANGE_LAST_SET,
            REG_NOTIFY_CHANGE_NAME, REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
            RegCreateKeyExW, RegDeleteKeyW, RegDeleteTreeW, RegDeleteValueW, RegEnumKeyExW, RegNotifyChangeKeyValue,
            RegOpenKeyExW, RegQueryInfoKeyW, RegQueryValueExW, RegSetValueExW,
        },
    },
    core::{HSTRING, PWSTR, Result},
};

use crate::signal::Signal;

/// An open key. Paths are below it.
pub struct Key(HKEY);

/// A value with its type, kept exactly as Windows stores it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    kind: REG_VALUE_TYPE,
    data: Vec<u8>,
}

impl Value {
    pub fn text(text: &str) -> Self {
        Self { kind: REG_SZ, data: text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() }
    }

    #[cfg(test)]
    pub fn from_number(number: u32) -> Self {
        Self { kind: REG_DWORD, data: number.to_le_bytes().into() }
    }

    /// `None` when it is no text.
    pub fn as_text(&self) -> Option<String> {
        let units: Vec<u16> = self.data.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
        let text = units.split(|unit| *unit == 0).next().unwrap_or_default();
        (self.kind == REG_SZ).then(|| String::from_utf16_lossy(text))
    }

    /// `None` when it is no number.
    pub fn number(&self) -> Option<u32> {
        let bytes = self.data.as_slice().try_into().ok()?;
        (self.kind == REG_DWORD).then(|| u32::from_le_bytes(bytes))
    }
}

impl Key {
    /// The settings of the signed-in user. Needs no admin rights.
    pub fn of_user() -> Self {
        Self(HKEY_CURRENT_USER)
    }

    /// `None` when there is no such key.
    pub fn open(&self, path: &str) -> Result<Option<Self>> {
        self.open_for(path, KEY_READ)
    }

    fn open_for(&self, path: &str, access: REG_SAM_FLAGS) -> Result<Option<Self>> {
        let mut key = HKEY::default();
        // SAFETY: `self` is open, and the path and `key` outlive the call.
        let opened = unsafe { RegOpenKeyExW(self.0, &HSTRING::from(path), None, access, &mut key) };
        Ok(found(opened)?.then_some(Self(key)))
    }

    /// Opens a key and makes it first when there is none.
    pub fn create(&self, path: &str) -> Result<Self> {
        let mut key = HKEY::default();
        let access = KEY_READ | KEY_WRITE;
        // SAFETY: `self` is open, and the path and `key` outlive the call.
        unsafe {
            RegCreateKeyExW(
                self.0,
                &HSTRING::from(path),
                None,
                None,
                REG_OPTION_NON_VOLATILE,
                access,
                None,
                &mut key,
                None,
            )
        }
        .ok()?;
        Ok(Self(key))
    }

    /// The value `name` of the key at `path`. An empty name is the key's own value.
    pub fn read(&self, path: &str, name: &str) -> Result<Option<Value>> {
        let Some(key) = self.open(path)? else { return Ok(None) };
        let name = HSTRING::from(name);
        let (mut kind, mut size) = (REG_VALUE_TYPE::default(), 0);
        // SAFETY: the key is open and everything outlives the call. Without a buffer Windows gives the size.
        let asked = unsafe { RegQueryValueExW(key.0, &name, None, Some(&mut kind), None, Some(&mut size)) };
        if !found(asked)? {
            return Ok(None);
        }
        let mut data = vec![0; size as usize];
        // SAFETY: as above, and Windows writes at most `size` bytes to `data`.
        unsafe { RegQueryValueExW(key.0, &name, None, Some(&mut kind), Some(data.as_mut_ptr()), Some(&mut size)) }
            .ok()?;
        data.truncate(size as usize);
        Ok(Some(Value { kind, data }))
    }

    /// The names of the keys directly inside.
    pub fn names(&self) -> Vec<String> {
        let mut names = Vec::new();
        // The longest name of a key, with the zero at its end.
        let mut name = [0; 256];
        loop {
            let mut length = name.len() as u32;
            let at = names.len() as u32;
            // SAFETY: the key is open, and Windows writes at most `length` letters to `name`.
            let read = unsafe {
                RegEnumKeyExW(self.0, at, Some(PWSTR(name.as_mut_ptr())), &mut length, None, None, None, None)
            };
            if read.is_err() {
                return names;
            }
            names.push(String::from_utf16_lossy(name.get(..length as usize).unwrap_or_default()));
        }
    }

    /// Sets `changed` once, when something in this key or below it changes.
    pub fn tell_changes(&self, changed: &Signal) -> Result<()> {
        let what = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET;
        // SAFETY: the key and the event are open. When either is closed Windows forgets the wish.
        unsafe { RegNotifyChangeKeyValue(self.0, true, what, Some(changed.handle()), true) }.ok()
    }

    /// Writes a value, or removes it for `None`.
    pub fn write(&self, path: &str, name: &str, value: Option<&Value>) -> Result<()> {
        let name = HSTRING::from(name);
        let Some(value) = value else {
            let Some(key) = self.open_for(path, KEY_WRITE)? else { return Ok(()) };
            // SAFETY: the key is open and the name outlives the call.
            return found(unsafe { RegDeleteValueW(key.0, &name) }).map(drop);
        };
        let key = self.create(path)?;
        // SAFETY: the key is open, and the name and the data outlive the call.
        unsafe { RegSetValueExW(key.0, &name, None, value.kind, Some(&value.data)) }.ok()
    }

    /// Removes the key at `path` when nothing is in it.
    pub fn remove_empty(&self, path: &str) -> Result<()> {
        let Some(key) = self.open(path)? else { return Ok(()) };
        let (mut keys, mut values) = (0, 0);
        // SAFETY: the key is open and the numbers outlive the call.
        unsafe {
            RegQueryInfoKeyW(
                key.0,
                None,
                None,
                None,
                Some(&mut keys),
                None,
                None,
                Some(&mut values),
                None,
                None,
                None,
                None,
            )
        }
        .ok()?;
        if keys + values > 0 {
            return Ok(());
        }
        // SAFETY: `self` is open and the path outlives the call. Windows refuses a key that has keys in it.
        found(unsafe { RegDeleteKeyW(self.0, &HSTRING::from(path)) }).map(drop)
    }

    /// Removes the key at `path` with everything in it.
    pub fn remove_all(&self, path: &str) -> Result<()> {
        // An empty path would mean everything below `self`.
        debug_assert!(!path.is_empty());
        // SAFETY: `self` is open and the path outlives the call.
        found(unsafe { RegDeleteTreeW(self.0, &HSTRING::from(path)) }).map(drop)
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: opened by us and closed once. Windows ignores this for its own fixed keys.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// False when the key or value does not exist.
fn found(result: WIN32_ERROR) -> Result<bool> {
    if result == ERROR_FILE_NOT_FOUND {
        return Ok(false);
    }
    result.ok()?;
    Ok(true)
}

#[cfg(test)]
#[path = "../../tests/unit/shell/registry.rs"]
pub(crate) mod tests;
