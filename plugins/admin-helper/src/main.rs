//! Started by the app, with admin rights, for one job. It ends when the job is done.

#![windows_subsystem = "windows"]

use std::{env, process::ExitCode};

use backend_core::operations::admin::AdminWork;
use backend_system::security;
use plugin_admin_helper::{Places, run};
use plugin_api::do_one_job;

fn main() -> ExitCode {
    let (Ok(()), Some(Ok(pipe)), Ok(own)) =
        (security::only_windows_libraries(), env::args_os().nth(1).map(|name| name.into_string()), env::current_exe())
    else {
        return ExitCode::FAILURE;
    };
    // Needed to see which program made the pipe when another person gave the admin rights. Without it that check fails.
    let _ = security::allow_seeing_programs();
    // The app is the program beside this one. Nobody else gets anything done.
    let done = do_one_job(&pipe, &own.with_file_name("Foldlark.exe"), |work, app| {
        let places = Places::of_windows().map_err(|_| "failed")?;
        if matches!(work, AdminWork::TakeOwnership(_) | AdminWork::GiveBack(_)) {
            // Everything else works only where an administrator may do it anyway.
            security::allow_all_files().map_err(|_| "access_denied")?;
        }
        run(work, app, &places)
    });
    if done.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
