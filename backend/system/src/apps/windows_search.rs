//! Asks the index of Windows Search, through the database interface that Windows brings along.

use std::path::{Path, PathBuf};

use windows::{
    Win32::{
        Foundation::{DISP_E_EXCEPTION, E_UNEXPECTED},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, CLSIDFromProgID, CoCreateInstance, DISPATCH_FLAGS, DISPATCH_METHOD,
                DISPATCH_PROPERTYGET, DISPPARAMS, IDispatch,
            },
            Ole::{SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound},
            Variant::{VARIANT, VT_ARRAY, VT_VARIANT},
        },
    },
    core::{BSTR, Error, GUID, HSTRING, PCWSTR, Result, w},
};

use crate::media::use_com;

const SOURCE: &str = "Provider=Search.CollatorDSO;Extended Properties='Application=Windows'";
/// Names are asked for in English, whatever Windows speaks.
const ENGLISH: u32 = 0x409;

/// Where Windows Search is to look.
#[derive(Clone, Copy, Debug)]
pub enum Area<'a> {
    Everywhere,
    /// Directly inside this folder.
    Folder(&'a Path),
    /// Inside this folder and all below it.
    Below(&'a Path),
}

/// Paths whose names have all `words`, the last changed first. Only places that Windows Search was told to index.
///
/// Fails with `not_running` when the service is off or missing. Waits for the answer, so not for the window's thread.
pub fn ask_windows_search(words: &[&str], area: Area, limit: usize) -> std::result::Result<Vec<PathBuf>, &'static str> {
    if words.is_empty() {
        return Ok(Vec::new());
    }
    use_com();
    ask(&query(words, area, limit)).map_err(|_| "not_running")
}

fn query(words: &[&str], area: Area, limit: usize) -> String {
    let address = |folder: &Path| {
        let folder = folder.to_string_lossy().replace('\\', "/");
        format!("file:{}", folder.trim_end_matches('/')).replace('\'', "''")
    };
    let place = match area {
        Area::Everywhere => "SCOPE='file:'".to_owned(),
        Area::Folder(folder) => format!("DIRECTORY='{}/'", address(folder)),
        Area::Below(folder) => format!("SCOPE='{}/'", address(folder)),
    };
    let names: String = words.iter().map(|word| format!(" AND System.FileName LIKE '%{}%'", plain(word))).collect();
    format!("SELECT TOP {limit} System.ItemUrl FROM SystemIndex WHERE {place}{names} ORDER BY System.DateModified DESC")
}

/// A word in which no letter means something else to the database.
fn plain(word: &str) -> String {
    let mut plain = String::with_capacity(word.len());
    for letter in word.chars() {
        match letter {
            '\'' => plain.push_str("''"),
            '%' | '_' | '[' => plain.extend(['[', letter, ']']),
            _ if letter.is_control() => {}
            _ => plain.push(letter),
        }
    }
    plain
}

fn ask(query: &str) -> Result<Vec<PathBuf>> {
    // SAFETY: a plain request for an object that Windows brings along.
    let connection: IDispatch = unsafe {
        let class = CLSIDFromProgID(w!("ADODB.Connection"))?;
        CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER)?
    };
    call(&connection, "Open", DISPATCH_METHOD, vec![SOURCE.into()])?;
    let answer = call(&connection, "Execute", DISPATCH_METHOD, vec![query.into()]).and_then(|rows| read(&rows));
    // It closes by itself when it is dropped, too.
    let _ = call(&connection, "Close", DISPATCH_METHOD, Vec::new());
    answer
}

fn read(answer: &VARIANT) -> Result<Vec<PathBuf>> {
    let rows = IDispatch::try_from(answer)?;
    if bool::try_from(&call(&rows, "EOF", DISPATCH_PROPERTYGET, Vec::new())?)? {
        return Ok(Vec::new());
    }
    let all = call(&rows, "GetRows", DISPATCH_METHOD, Vec::new())?;
    let mut paths = Vec::new();
    // SAFETY: the type is checked before the array is read, `all` keeps the array alive, and each element is a
    // VARIANT that owns its text and frees it when it is dropped.
    unsafe {
        let inner = &all.Anonymous.Anonymous;
        if inner.vt.0 != VT_ARRAY.0 | VT_VARIANT.0 {
            return Err(E_UNEXPECTED.into());
        }
        let array = inner.Anonymous.parray;
        // The first index is the column, and there is one.
        for row in SafeArrayGetLBound(array, 2)?..=SafeArrayGetUBound(array, 2)? {
            let mut value = VARIANT::default();
            SafeArrayGetElement(array, [0, row].as_ptr(), (&raw mut value).cast())?;
            // A row without an address is not a file.
            paths.extend(BSTR::try_from(&value).ok().and_then(|address| path(&address.to_string())));
        }
    }
    Ok(paths)
}

/// `file:C:/a/b.txt` as a path. `None` for what is not a file, such as a mail.
fn path(address: &str) -> Option<PathBuf> {
    let path = address.strip_prefix("file:")?.replace('/', "\\");
    Some(path.into())
}

/// Calls something of an object by its name.
fn call(object: &IDispatch, name: &str, how: DISPATCH_FLAGS, mut values: Vec<VARIANT>) -> Result<VARIANT> {
    // Windows wants the last one first.
    values.reverse();
    let name = HSTRING::from(name);
    let (mut id, mut result) = (0, VARIANT::default());
    let given = DISPPARAMS { rgvarg: values.as_mut_ptr(), cArgs: values.len() as u32, ..Default::default() };
    // SAFETY: `name`, `values` and `result` live until the call returns, and `given` tells how many values there are.
    let done = unsafe {
        object.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, ENGLISH, &mut id)?;
        object.Invoke(id, &GUID::zeroed(), ENGLISH, how, &given, Some(&mut result), None, None)
    };
    done.map_err(|error| if error.code() == DISP_E_EXCEPTION { Error::from(E_UNEXPECTED) } else { error })?;
    Ok(result)
}

#[cfg(test)]
#[path = "../../tests/unit/apps/windows_search.rs"]
mod tests;
