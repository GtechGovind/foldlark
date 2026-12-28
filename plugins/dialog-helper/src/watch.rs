//! Hears from Windows which window is in front, and keeps the button beside an Open or Save window.
//!
//! Windows calls us in our own program. Nothing of ours is loaded into others, and no keys are read.

use std::{
    cell::Cell,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use plugin_api::{
    Reply,
    dialogs::{DialogNews, DialogWords},
};
use windows::{
    Win32::{
        Foundation::{HWND, WAIT_FAILED},
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            WindowsAndMessaging::{
                DispatchMessageW, EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, GetForegroundWindow,
                GetWindowThreadProcessId, MSG, MsgWaitForMultipleObjects, OBJID_WINDOW, PM_REMOVE, PeekMessageW,
                QS_ALLINPUT, SetForegroundWindow, TranslateMessage, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
            },
        },
    },
    core::{Error, Result},
};

use crate::{bar::Bar, dialog, dialog::Dialog, folders};

/// How soon a stop is noticed. Everything else wakes us by itself.
const REST: Duration = Duration::from_millis(500);
/// While a window puts itself together, we look again this often, and no longer than that.
const LOOK: Duration = Duration::from_millis(60);
const LOOK_LIMIT: Duration = Duration::from_secs(10);
const ALIVE: Duration = Duration::from_secs(20);

thread_local! {
    /// The window that came to the front, until the loop looks at it.
    static IN_FRONT: Cell<Option<HWND>> = const { Cell::new(None) };
    /// A window we stand by was moved or closed.
    static MOVED: Cell<bool> = const { Cell::new(false) };
}

/// Until the app cancels it.
pub fn run(words: &DialogWords, reply: &Reply) -> Result<()> {
    let front = Hook::new(EVENT_SYSTEM_FOREGROUND, 0)?;
    let mut watch = Watch { bar: Bar::new(words)?, at: None, coming: None, showing: None };
    // SAFETY: a plain question.
    IN_FRONT.set(Some(unsafe { GetForegroundWindow() }));
    let mut told = Instant::now();
    while !reply.is_cancelled() {
        if let Some(window) = IN_FRONT.take() {
            watch.came_to_front(window);
        }
        watch.look(reply);
        // Nobody tells us when it closes without another window coming to the front.
        if MOVED.take() || watch.at.as_ref().is_some_and(|(dialog, _)| !dialog.is_open()) {
            watch.follow();
        }
        if watch.bar.was_pressed() {
            watch.choose();
        }
        if told.elapsed() >= ALIVE {
            told = Instant::now();
            reply.part(&DialogNews::Alive);
        }
        wait(if watch.coming.is_some() { LOOK } else { REST })?;
    }
    drop(front);
    Ok(())
}

struct Watch {
    bar: Bar,
    /// The window we stand by, and what tells us that it moves.
    at: Option<(Dialog, Hook)>,
    /// A new window that may become one, and since when.
    coming: Option<(HWND, Instant)>,
    /// Shows the chosen folder. One at a time.
    showing: Option<JoinHandle<()>>,
}

impl Watch {
    fn came_to_front(&mut self, window: HWND) {
        if self.at.as_ref().is_some_and(|(dialog, _)| dialog.window == window) {
            return self.follow();
        }
        self.bar.hide();
        self.at = None;
        self.coming = dialog::is_candidate(window).then(|| (window, Instant::now()));
    }

    fn look(&mut self, reply: &Reply) {
        let Some((window, since)) = self.coming else { return };
        let found = Dialog::find(window).and_then(|dialog| {
            let mut program = 0;
            // SAFETY: `program` is a local, and a window that is gone gives no number.
            unsafe { GetWindowThreadProcessId(window, Some(&raw mut program)) };
            Some((dialog, Hook::new(EVENT_OBJECT_LOCATIONCHANGE, program).ok()?))
        });
        if let Some(found) = found {
            self.at = Some(found);
            self.coming = None;
            reply.part(&DialogNews::Opened);
            self.follow();
        } else if since.elapsed() > LOOK_LIMIT {
            self.coming = None;
        }
    }

    /// Stays beside the window, or goes with it.
    fn follow(&mut self) {
        match &self.at {
            Some((dialog, _)) if dialog.is_open() => self.bar.stand_by(dialog.window),
            _ => {
                self.bar.hide();
                self.at = None;
            }
        }
    }

    fn choose(&mut self) {
        let Some((dialog, _)) = &self.at else { return };
        let dialog = *dialog;
        if self.showing.as_ref().is_some_and(|showing| !showing.is_finished()) {
            return;
        }
        let chosen = self.bar.choose(folders());
        // The menu had the keyboard. SAFETY: a window that is gone is an error, which changes nothing.
        let _ = unsafe { SetForegroundWindow(dialog.window) };
        if let Some(folder) = chosen.filter(|_| dialog.is_open()) {
            // On its own thread, because a sleeping drive or a program that hangs may take a while.
            let show = move || {
                // Gone since we listed it: the window would show an error of its own.
                if folder.is_dir() {
                    dialog.show(&folder);
                }
            };
            self.showing = thread::Builder::new().name("show folder".into()).spawn(show).ok();
        }
    }
}

/// Asks Windows to call [`happened`] on this thread, until it is dropped.
struct Hook(HWINEVENTHOOK);

impl Hook {
    /// For one program, or for all with 0.
    fn new(event: u32, program: u32) -> Result<Self> {
        let how = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        // SAFETY: the function stays for the life of the program, and runs on this thread while it waits.
        let hook = unsafe { SetWinEventHook(event, event, None, Some(happened), program, 0, how) };
        if hook.is_invalid() { Err(Error::from_thread()) } else { Ok(Self(hook)) }
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: made in `new`, on this same thread.
        let _ = unsafe { UnhookWinEvent(self.0) };
    }
}

unsafe extern "system" fn happened(
    _: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    // The pointer and the text cursor move too.
    if object != OBJID_WINDOW.0 {
        return;
    }
    if event == EVENT_SYSTEM_FOREGROUND { IN_FRONT.set(Some(window)) } else { MOVED.set(true) }
}

/// Handles what Windows has for us, and waits for more.
fn wait(limit: Duration) -> Result<()> {
    let mut message = MSG::default();
    // SAFETY: `message` is a local, and only messages of this thread arrive.
    unsafe {
        if MsgWaitForMultipleObjects(None, false, limit.as_millis() as u32, QS_ALLINPUT) == WAIT_FAILED {
            return Err(Error::from_thread());
        }
        while PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&raw const message);
            DispatchMessageW(&raw const message);
        }
    }
    Ok(())
}
