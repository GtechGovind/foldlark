//! Reads and changes values below one key of the registry.
//!
//! The key is given by whoever uses it, so tests work below a key of their own.

use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, HANDLE, WIN32_ERROR},
        System::Registry::{
            HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_DWORD,
            REG_EXPAND_SZ, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS,
            REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteTreeW,
            RegDeleteValueW, RegEnumKeyExW, RegEnumValueW, RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW,
            RegQueryInfoKeyW, RegQueryValueExW, RegSetValueExW,
        },
    },
    core::{HSTRING, PWSTR, Result},
};

use crate::signal::Signal;

/// An open key. Paths are below it.
pub struct Key(HKEY);

/// Is set once something changes in a key.
pub struct Heard {
    /// Must close first, because that sets the signal too.
    _key: Key,
    signal: Signal,
}

impl Heard {
    /// For waiting on several things at once. Valid as long as this lives.
    pub fn handle(&self) -> HANDLE {
        self.signal.handle()
    }
}

/// A value with its type, kept exactly as Windows stores it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    pub(super) kind: REG_VALUE_TYPE,
    pub(super) data: Vec<u8>,
}

impl Value {
    /// `None` for a value that is not a number of 32 bits.
    pub fn number(&self) -> Option<u32> {
        let bytes = self.data.as_slice().try_into().ok().filter(|_| self.kind == REG_DWORD)?;
        Some(u32::from_le_bytes(bytes))
    }

    pub fn text(text: &str) -> Self {
        Self { kind: REG_SZ, data: text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() }
    }

    /// Text in which Windows fills in names such as `%USERPROFILE%`.
    pub fn expandable(text: &str) -> Self {
        Self { kind: REG_EXPAND_SZ, ..Self::text(text) }
    }

    /// The same kind of text with other words.
    pub fn with_text(&self, text: &str) -> Self {
        Self { kind: self.kind, ..Self::text(text) }
    }

    /// `None` when it is a number or damaged. Names such as `%USERPROFILE%` stay as they are.
    pub fn as_text(&self) -> Option<String> {
        if ![REG_SZ, REG_EXPAND_SZ].contains(&self.kind) {
            return None;
        }
        let units: Vec<u16> = self.data.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
        String::from_utf16(units.split(|unit| *unit == 0).next()?).ok()
    }

    pub fn bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }

    #[cfg(test)]
    pub fn from_number(number: u32) -> Self {
        Self { kind: REG_DWORD, data: number.to_le_bytes().into() }
    }
}

impl Key {
    /// The settings of the signed-in user. Needs no admin rights.
    pub fn of_user() -> Self {
        Self(HKEY_CURRENT_USER)
    }

    /// What the programs of this PC wrote about kinds of files, for this user and for all. Only to read.
    pub fn of_classes() -> Self {
        Self(HKEY_CLASSES_ROOT)
    }

    /// The settings for all users. Only to read.
    pub fn of_machine() -> Self {
        Self(HKEY_LOCAL_MACHINE)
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

    /// The value `name` at `path` as text. `None` also when it cannot be read.
    pub fn text(&self, path: &str, name: &str) -> Option<String> {
        self.read(path, name).ok()??.as_text()
    }

    pub fn number(&self, path: &str, name: &str) -> Option<u32> {
        self.read(path, name).ok()??.number()
    }

    /// The names of the values of this key.
    pub fn value_names(&self) -> Vec<String> {
        // Longer names than this are of no use to us, and end the list.
        let mut name = [0; 1024];
        let next = |at| {
            let mut length = name.len() as u32;
            let text = Some(PWSTR(name.as_mut_ptr()));
            // SAFETY: the key is open, and Windows gets the length of `name`.
            let result = unsafe { RegEnumValueW(self.0, at, text, &mut length, None, None, None, None) };
            result.is_ok().then(|| String::from_utf16_lossy(&name[..length as usize]))
        };
        (0..).map_while(next).collect()
    }

    /// The names of the keys right below this one, in the order Windows has them.
    pub fn names(&self) -> Vec<String> {
        // The longest name Windows allows, and its end mark.
        let mut name = [0; 256];
        let next = |at| {
            let mut length = name.len() as u32;
            let text = Some(PWSTR(name.as_mut_ptr()));
            // SAFETY: the key is open, and Windows gets the length of `name`.
            let result = unsafe { RegEnumKeyExW(self.0, at, text, &mut length, None, None, None, None) };
            result.is_ok().then(|| String::from_utf16_lossy(&name[..length as usize]))
        };
        (0..).map_while(next).collect()
    }

    /// Sets `changed` once, when something in this key or below it changes.
    pub fn tell_changes(&self, changed: &Signal) -> Result<()> {
        self.tell(changed, true)
    }

    fn tell(&self, changed: &Signal, below: bool) -> Result<()> {
        let what = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET;
        // SAFETY: the key and the event are open. When either is closed Windows forgets the wish.
        unsafe { RegNotifyChangeKeyValue(self.0, below, what, Some(changed.handle()), true) }.ok()
    }

    /// Hears the next change of the names and values in the key at `path`, or also in all keys below it.
    /// Only while the thread that asks goes on. `None` when there is no such key.
    pub fn hear(&self, path: &str, below: bool) -> Option<Heard> {
        let key = self.open(path).ok()??;
        let signal = Signal::new().ok()?;
        key.tell(&signal, below).ok()?;
        Some(Heard { _key: key, signal })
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

/// The text that a key has without a name, with its variables such as `%SystemRoot%` filled in.
pub(crate) fn registry_text(root: HKEY, path: &str) -> Option<String> {
    let mut text = [0_u16; 1024];
    let mut size = u32::try_from(size_of_val(&text)).ok()?;
    // SAFETY: Windows writes at most `size` bytes to `text`, and both outlive the call.
    let read = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(path),
            None,
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let text = String::from_utf16(text.split(|unit| *unit == 0).next()?).ok()?;
    (read.is_ok() && !text.is_empty()).then_some(text)
}

#[cfg(test)]
#[path = "../../tests/unit/shell/registry.rs"]
pub(crate) mod tests;
