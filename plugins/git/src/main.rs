#![windows_subsystem = "windows"]
//! Answers the app. See the library beside this file.

use std::io;

use windows::Win32::System::{
    SystemServices::PROCESS_MITIGATION_CHILD_PROCESS_POLICY,
    Threading::{
        BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, ProcessChildProcessPolicy, SetPriorityClass,
        SetProcessMitigationPolicy,
    },
};

fn main() -> io::Result<()> {
    lock_down();
    plugin_api::serve("git", |question, reply| {
        plugin_git::answer(question, &|part| reply.part(&part), &|| reply.is_cancelled())
    })
}

/// Windows itself then refuses to start another program from here, whatever a repository may contain.
fn lock_down() {
    let mut child = PROCESS_MITIGATION_CHILD_PROCESS_POLICY::default();
    child.Anonymous.Flags = 1;
    // SAFETY: the value lives through the call and has the size we say. The handle always means this program.
    // On an old Windows this fails, and the program still has no code that starts another one.
    unsafe {
        let size = size_of_val(&child);
        let _ = SetProcessMitigationPolicy(ProcessChildProcessPolicy, (&raw const child).cast(), size);
        // Looking through a large project must not slow down anything the user does.
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    }
}
