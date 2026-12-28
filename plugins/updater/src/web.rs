//! Reads one file from the web, through Windows, with its proxy and its certificates.

use std::{
    ffi::c_void,
    sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel},
    thread,
    time::Duration,
};

use backend_core::logs::ledger::{self, Purpose};
use windows::{
    Win32::Networking::WinHttp::{
        ERROR_WINHTTP_CANNOT_CONNECT, ERROR_WINHTTP_NAME_NOT_RESOLVED, ERROR_WINHTTP_SECURE_FAILURE,
        ERROR_WINHTTP_TIMEOUT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_AUTHENTICATION,
        WINHTTP_DISABLE_COOKIES, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_DISABLE_FEATURE,
        WINHTTP_OPTION_URL, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
        WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpQueryOption, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    },
    core::{Error, HRESULT, HSTRING, PCWSTR, w},
};

/// How long Windows waits for each step, in milliseconds.
const LIMIT_MS: i32 = 20_000;
/// How often a waiting reader looks whether it was stopped.
const LOOK: Duration = Duration::from_millis(50);
const PIECE: usize = 1 << 16;
/// Pieces that may wait for a slow disk.
const WAITING: usize = 16;

/// Who has our releases.
#[derive(Debug)]
pub struct Server {
    pub host: &'static str,
    pub port: u16,
    /// Off only for a test on this PC.
    pub is_secure: bool,
    /// The page of all releases, without a slash at the end.
    pub releases: &'static str,
}

type Piece = Result<Vec<u8>, &'static str>;

/// The file at `path`, piece by piece as it arrives. After an error comes nothing more.
///
/// Another thread reads it, because Windows does not let a waiting one stop.
pub fn get<'a>(
    server: &'static Server,
    path: String,
    is_stopped: &'a dyn Fn() -> bool,
) -> Result<Pieces<'a>, &'static str> {
    let (sender, pieces) = sync_channel(WAITING);
    let read = move || {
        if let Err(code) = read(server, &path, &sender) {
            // Nobody may listen any more.
            let _ = sender.send(Err(code));
        }
    };
    thread::Builder::new().name("web".into()).spawn(read).map_err(|_| "no_thread")?;
    Ok(Pieces { pieces, is_stopped })
}

pub struct Pieces<'a> {
    pieces: Receiver<Piece>,
    is_stopped: &'a dyn Fn() -> bool,
}

impl Iterator for Pieces<'_> {
    type Item = Piece;

    fn next(&mut self) -> Option<Piece> {
        loop {
            if (self.is_stopped)() {
                return Some(Err("stopped"));
            }
            match self.pieces.recv_timeout(LOOK) {
                Ok(piece) => return Some(piece),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }
}

/// Sends the file to `to`, until nobody wants the rest.
fn read(server: &Server, path: &str, to: &SyncSender<Piece>) -> Result<(), &'static str> {
    if !server.is_secure && server.host != "127.0.0.1" {
        return Err("not_secure");
    }
    let mut line = ledger::connect(server.host, Purpose::Update);
    let secure = if server.is_secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
    let (host, path) = (HSTRING::from(server.host), HSTRING::from(path));
    // No cookies and no sign-in: nothing may tell one user from another.
    let features = (WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION).to_le_bytes();
    let mut status = 0_u32;
    let mut size = size_of_val(&status) as u32;
    // SAFETY: each handle is checked and lives until the end of the function, the ones inside another are closed
    // first. All texts and numbers outlive the calls, and `status` has the size we say.
    let request = unsafe {
        let session = Handle::new(WinHttpOpen(w!("Foldlark"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(session.0, LIMIT_MS, LIMIT_MS, LIMIT_MS, LIMIT_MS).map_err(code)?;
        let connection = Handle::new(WinHttpConnect(session.0, &host, server.port, 0))?;
        let request =
            Handle::new(WinHttpOpenRequest(connection.0, w!("GET"), &path, None, None, std::ptr::null(), secure))?;
        WinHttpSetOption(Some(request.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&features)).map_err(code)?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(code)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(code)?;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut size,
            std::ptr::null_mut(),
        )
        .map_err(code)?;
        [request, connection, session]
    };
    // The page may send Windows on to another computer, which holds the file. That is one more connection.
    if let Some(host) = answered_by(&request[0]).filter(|host| !host.eq_ignore_ascii_case(server.host)) {
        line = ledger::connect(&host, Purpose::Update);
    }
    match status {
        200 => {}
        404 => return Err("no_release"),
        _ => return Err("refused"),
    }
    loop {
        let (mut piece, mut read) = (vec![0; PIECE], 0);
        // SAFETY: the request is open, and Windows writes at most `PIECE` bytes into `piece`.
        unsafe { WinHttpReadData(request[0].0, piece.as_mut_ptr().cast(), PIECE as u32, &mut read) }.map_err(code)?;
        piece.truncate(read as usize);
        line.received(read.into());
        if piece.is_empty() || to.send(Ok(piece)).is_err() {
            return Ok(());
        }
    }
}

/// The computer that the answer came from.
fn answered_by(request: &Handle) -> Option<String> {
    let mut address = [0_u16; 4096];
    let mut size = size_of_val(&address) as u32;
    // SAFETY: the request is open, and Windows writes at most `size` bytes into `address`.
    unsafe {
        WinHttpQueryOption(request.0, WINHTTP_OPTION_URL, Some(address.as_mut_ptr().cast()), &mut size).ok()?;
    }
    host(&String::from_utf16_lossy(address.get(..size as usize / 2)?)).map(str::to_owned)
}

/// The `github.com` of `https://github.com:443/one`.
fn host(address: &str) -> Option<&str> {
    let rest = address.split_once("://")?.1;
    rest.split(['/', ':', '?', '\0']).next().filter(|host| !host.is_empty())
}

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, &'static str> {
        if handle.is_null() { Err(code(Error::from_thread())) } else { Ok(Self(handle)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and nobody uses it after this.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn code(error: Error) -> &'static str {
    let is = |number: u32| error.code() == HRESULT::from_win32(number);
    if [ERROR_WINHTTP_NAME_NOT_RESOLVED, ERROR_WINHTTP_CANNOT_CONNECT, ERROR_WINHTTP_TIMEOUT].into_iter().any(is) {
        "offline"
    } else if is(ERROR_WINHTTP_SECURE_FAILURE) {
        "not_secure"
    } else {
        "cut_off"
    }
}

#[cfg(test)]
#[path = "../tests/unit/web.rs"]
mod tests;
