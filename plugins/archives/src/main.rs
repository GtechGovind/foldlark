#![windows_subsystem = "windows"]
//! Answers the app. See the library beside this file.

use std::io;

use windows::Win32::System::{
    SystemServices::{
        PROCESS_MITIGATION_CHILD_PROCESS_POLICY, PROCESS_MITIGATION_DYNAMIC_CODE_POLICY,
        PROCESS_MITIGATION_EXTENSION_POINT_DISABLE_POLICY,
    },
    Threading::{
        PROCESS_MITIGATION_POLICY, ProcessChildProcessPolicy, ProcessDynamicCodePolicy,
        ProcessExtensionPointDisablePolicy, SetProcessMitigationPolicy,
    },
};

fn main() -> io::Result<()> {
    lock_down();
    plugin_api::serve("archives", |question, reply| {
        plugin_archives::answer(question, &|part| reply.part(&part) && reply.may_go_on())
    })
}

/// Takes away what this program never needs, so a hostile archive that breaks in gains little: starting other
/// programs, making new code, and loading old kinds of add-ons.
fn lock_down() {
    let mut child = PROCESS_MITIGATION_CHILD_PROCESS_POLICY::default();
    child.Anonymous.Flags = 1;
    let mut code = PROCESS_MITIGATION_DYNAMIC_CODE_POLICY::default();
    code.Anonymous.Flags = 1;
    let mut add_ons = PROCESS_MITIGATION_EXTENSION_POINT_DISABLE_POLICY::default();
    add_ons.Anonymous.Flags = 1;
    set(ProcessChildProcessPolicy, &child);
    set(ProcessDynamicCodePolicy, &code);
    set(ProcessExtensionPointDisablePolicy, &add_ons);
}

fn set<T>(policy: PROCESS_MITIGATION_POLICY, value: &T) {
    // SAFETY: the value lives through the call and has the size we say. An old Windows refuses, and then the
    // program works as before.
    let _ = unsafe { SetProcessMitigationPolicy(policy, (&raw const *value).cast(), size_of::<T>()) };
}
