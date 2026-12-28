//! Requests through Windows' own WinHTTP, which knows the proxy of this PC and checks certificates.

use std::{
    ffi::c_void,
    ptr,
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{ERROR_IO_PENDING, GetLastError},
        Networking::WinHttp::*,
    },
    core::{HSTRING, PCWSTR, w},
};

use backend_core::logs::ledger::{self, Connection, Purpose};

use super::answer::Answer;
use crate::session::{CANCELLED, FAILED, GONE, Problem};

/// Milliseconds.
const PATIENCE: i32 = 15_000;
const SILENCE: i32 = 60_000;

/// One of WinHTTP's handles. It is closed at the end.
struct Handle(*mut c_void);

// SAFETY: WinHTTP lets every thread use its handles.
unsafe impl Send for Handle {}
// SAFETY: as above.
unsafe impl Sync for Handle {}

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, Problem> {
        if handle.is_null() { Err(FAILED) } else { Ok(Self(handle)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is open and nobody uses it after this.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// The way to one server. Connections stay open between requests.
pub struct Http {
    // It goes before the session it belongs to.
    server: Handle,
    _session: Handle,
    is_plain: bool,
    is_stopped: Arc<AtomicBool>,
    /// In the list of connections, for all requests together.
    line: Arc<Connection>,
}

pub struct Request<'a> {
    pub verb: &'a str,
    /// With what comes after a question mark, and already encoded.
    pub address: &'a str,
    pub headers: &'a [(&'a str, String)],
}

impl Http {
    pub fn new(host: &str, port: u16, is_plain: bool) -> Result<Self, Problem> {
        let line = Arc::new(ledger::connect(host, Purpose::RemoteFiles));
        // SAFETY: the texts live through the calls.
        unsafe {
            let session = Handle::new(WinHttpOpen(
                w!("Foldlark"),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                None,
                None,
                WINHTTP_FLAG_ASYNC,
            ))?;
            WinHttpSetTimeouts(session.0, PATIENCE, PATIENCE, SILENCE, SILENCE).map_err(|_| FAILED)?;
            // Older ways to encrypt can be broken.
            let safe = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
            set(&session, WINHTTP_OPTION_SECURE_PROTOCOLS, safe)?;
            WinHttpSetStatusCallback(session.0, Some(told), WINHTTP_CALLBACK_FLAG_ALL_NOTIFICATIONS, 0);
            let server = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), port, 0))?;
            Ok(Self { server, _session: session, is_plain, is_stopped: Arc::default(), line })
        }
    }

    /// From then on, every request of this server fails at once.
    pub fn stopper(&self) -> Arc<AtomicBool> {
        self.is_stopped.clone()
    }

    /// Sends a request with everything that `body` gives, which must be `size` bytes.
    pub fn send(
        &self,
        request: &Request,
        size: u64,
        body: &mut dyn FnMut(&mut Vec<u8>) -> Result<(), Problem>,
    ) -> Result<Answer, Problem> {
        let mut call = self.open(request)?;
        let mut headers = String::new();
        for (name, value) in request.headers {
            // A new line would begin another header.
            if value.contains(['\r', '\n', '\0']) {
                return Err(FAILED);
            }
            headers += &format!("{name}: {value}\r\n");
        }
        if size > 0 || matches!(request.verb, "PUT" | "POST") {
            headers += &format!("Content-Length: {size}\r\n");
        }
        let headers: Vec<u16> = headers.encode_utf16().collect();
        let headers = (!headers.is_empty()).then_some(&headers[..]);
        self.line.sent(headers.map_or(0, <[u16]>::len) as u64);
        // The length is in the headers, because this number ends at four gigabytes.
        let total = if size > 0 { WINHTTP_IGNORE_REQUEST_TOTAL_LENGTH } else { 0 };
        // SAFETY: Windows copies the headers during the call, and `call` keeps what its number stands for.
        call.wait_for(|handle, context| unsafe { WinHttpSendRequest(handle, headers, None, 0, total, context) })?;
        let mut left = size;
        while left > 0 {
            call.buffer.clear();
            body(&mut call.buffer)?;
            if call.buffer.is_empty() || call.buffer.len() as u64 > left {
                return Err("changed_meanwhile");
            }
            left -= call.buffer.len() as u64;
            let (bytes, length) = (call.buffer.as_ptr().cast(), call.buffer.len() as u32);
            // SAFETY: the buffer belongs to `call`, which lives until Windows is done with it.
            call.wait_for(|handle, _| unsafe { WinHttpWriteData(handle, Some(bytes), length, ptr::null_mut()) })?;
            self.line.sent(length.into());
        }
        // SAFETY: the request was sent.
        call.wait_for(|handle, _| unsafe { WinHttpReceiveResponse(handle, ptr::null_mut()) })?;
        Answer::new(call)
    }

    fn open(&self, request: &Request) -> Result<Call, Problem> {
        let flags = if self.is_plain { WINHTTP_OPEN_REQUEST_FLAGS(0) } else { WINHTTP_FLAG_SECURE };
        // What is encoded must reach the server as it is, because it is what was signed.
        let flags = flags | WINHTTP_FLAG_ESCAPE_DISABLE | WINHTTP_FLAG_ESCAPE_DISABLE_QUERY;
        // SAFETY: the texts live through the call, and the server's handle is open.
        let handle = Handle::new(unsafe {
            WinHttpOpenRequest(
                self.server.0,
                &HSTRING::from(request.verb),
                &HSTRING::from(request.address),
                None,
                None,
                ptr::null(),
                flags,
            )
        })?;
        // Another address would get the password too, and Windows must not send that of its user.
        let off = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        set(&handle, WINHTTP_OPTION_DISABLE_FEATURE, off)?;
        let news = Arc::new(News::default());
        // Windows gives this back when the handle is closed, which ends this use of it.
        let context = Arc::into_raw(news.clone()) as usize;
        if set_context(&handle, context).is_err() {
            // SAFETY: Windows did not take it.
            drop(unsafe { Arc::from_raw(context as *const News) });
            return Err(FAILED);
        }
        Ok(Call {
            handle: Some(handle),
            news,
            context,
            buffer: Vec::new(),
            is_stopped: self.is_stopped.clone(),
            line: self.line.clone(),
        })
    }
}

fn set(handle: &Handle, option: u32, value: u32) -> Result<(), Problem> {
    // SAFETY: these options are numbers of four bytes.
    unsafe { WinHttpSetOption(Some(handle.0), option, Some(&value.to_ne_bytes())) }.map_err(|_| FAILED)
}

fn set_context(handle: &Handle, context: usize) -> Result<(), Problem> {
    // SAFETY: this option has the size of a pointer.
    unsafe { WinHttpSetOption(Some(handle.0), WINHTTP_OPTION_CONTEXT_VALUE, Some(&context.to_ne_bytes())) }
        .map_err(|_| FAILED)
}

/// One request that is on its way.
pub struct Call {
    /// `None` only while it is dropped.
    handle: Option<Handle>,
    news: Arc<News>,
    context: usize,
    /// Windows reads and writes here while it works.
    pub buffer: Vec<u8>,
    is_stopped: Arc<AtomicBool>,
    line: Arc<Connection>,
}

#[derive(Default)]
struct News {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    /// How the last step ended. The number is of bytes that were read.
    ended: Option<Result<usize, u32>>,
    is_closed: bool,
}

impl Call {
    fn raw(&self) -> *mut c_void {
        self.handle.as_ref().map_or(ptr::null_mut(), |handle| handle.0)
    }

    /// Starts one step and waits for its end.
    fn wait_for(
        &mut self,
        start: impl FnOnce(*mut c_void, usize) -> windows::core::Result<()>,
    ) -> Result<usize, Problem> {
        self.news.lock().ended = None;
        if start(self.raw(), self.context).is_err() {
            // SAFETY: it only reads a number.
            let error = unsafe { GetLastError() };
            if error != ERROR_IO_PENDING {
                return Err(problem(error.0));
            }
        }
        let mut state = self.news.lock();
        loop {
            if self.is_stopped.load(Ordering::SeqCst) {
                return Err(CANCELLED);
            }
            if let Some(ended) = state.ended.take() {
                return ended.map_err(problem);
            }
            let limit = Duration::from_millis(50);
            state = self.news.changed.wait_timeout(state, limit).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Reads the next bytes into the buffer. None are left when it stays empty.
    pub fn read(&mut self, most: usize) -> Result<(), Problem> {
        self.buffer.resize(most, 0);
        let place = self.buffer.as_mut_ptr().cast();
        // SAFETY: the buffer has room for so many bytes and lives until Windows is done with it.
        let size =
            self.wait_for(|handle, _| unsafe { WinHttpReadData(handle, place, most as u32, ptr::null_mut()) })?;
        self.buffer.truncate(size);
        self.line.received(size as u64);
        Ok(())
    }

    /// A header of the answer.
    pub fn header(&self, name: &str) -> Option<String> {
        self.query(WINHTTP_QUERY_CUSTOM, &HSTRING::from(name), &mut 0)
    }

    /// All headers with this name.
    pub fn headers(&self, name: &str) -> Vec<String> {
        let mut next = 0;
        // Every call moves `next` on.
        std::iter::from_fn(|| self.query(WINHTTP_QUERY_CUSTOM, &HSTRING::from(name), &mut next)).take(16).collect()
    }

    pub fn status(&self) -> Option<u16> {
        self.query(WINHTTP_QUERY_STATUS_CODE, &HSTRING::new(), &mut 0)?.parse().ok()
    }

    fn query(&self, what: u32, name: &HSTRING, next: &mut u32) -> Option<String> {
        let mut text = vec![0_u16; 8 * 1024];
        let mut size = (text.len() * 2) as u32;
        let name = if name.is_empty() { PCWSTR::null() } else { PCWSTR(name.as_ptr()) };
        // SAFETY: the size is that of the buffer in bytes, and all of it lives through the call.
        unsafe { WinHttpQueryHeaders(self.raw(), what, name, Some(text.as_mut_ptr().cast()), &mut size, next) }.ok()?;
        Some(String::from_utf16_lossy(text.get(..size as usize / 2)?))
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        drop(self.handle.take());
        // Until Windows says so, it may still use the buffer.
        let mut state = self.news.lock();
        while !state.is_closed {
            state = self.news.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl News {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Windows calls this from its own threads.
unsafe extern "system" fn told(_: *mut c_void, context: usize, status: u32, info: *mut c_void, length: u32) {
    // Handles of whole servers have no context.
    if context == 0 {
        return;
    }
    let news = context as *const News;
    if status == WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING {
        // SAFETY: this is the last call for this handle, so it ends the use that `open` began.
        let news = unsafe { Arc::from_raw(news) };
        news.lock().is_closed = true;
        news.changed.notify_all();
        return;
    }
    let ended = match status {
        WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE
        | WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE
        | WINHTTP_CALLBACK_STATUS_WRITE_COMPLETE => Ok(0),
        WINHTTP_CALLBACK_STATUS_READ_COMPLETE => Ok(length as usize),
        // SAFETY: with this status, Windows gives this structure.
        WINHTTP_CALLBACK_STATUS_REQUEST_ERROR => Err(unsafe { (*info.cast::<WINHTTP_ASYNC_RESULT>()).dwError }),
        _ => return,
    };
    // SAFETY: Windows has this until the handle is closed, which was not yet said.
    let news = unsafe { &*news };
    news.lock().ended = Some(ended);
    news.changed.notify_all();
}

fn problem(error: u32) -> Problem {
    match error {
        ERROR_WINHTTP_SECURE_FAILURE | ERROR_WINHTTP_CLIENT_AUTH_CERT_NEEDED => "not_trusted",
        ERROR_WINHTTP_NAME_NOT_RESOLVED => "unknown_host",
        ERROR_WINHTTP_CANNOT_CONNECT => "refused",
        _ => GONE,
    }
}
