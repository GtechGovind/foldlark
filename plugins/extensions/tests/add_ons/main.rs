//! Add-ons from their zip file to their answers, good ones and hostile ones. This test copies itself: once as the
//! app and once as the plugin for archives. The add-ons are the examples of this package.

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

#[path = "../../../archives/tests/archives/build.rs"]
#[allow(dead_code)]
mod build;
mod checks;

use std::{fs, process::Command};

fn main() {
    let program = std::env::current_exe().unwrap();
    match program.file_name().unwrap().to_str().unwrap() {
        "foldlark-archives.exe" => {
            return plugin_api::serve("archives", |question, reply| {
                plugin_archives::answer(question, &|part| reply.part(&part))
            })
            .unwrap();
        }
        "app.exe" => return checks::all(program.parent().unwrap()),
        _ => {}
    }
    // Cargo builds them beside the tests, but does not say where.
    let mut above = program.ancestors().map(|folder| folder.join("examples"));
    let examples = above.find(|folder| folder.join("hostile.exe").exists()).expect("run the whole package's tests");
    let folder = std::env::temp_dir().join(format!("foldlark-add-ons-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    for name in ["app.exe", "foldlark-archives.exe"] {
        fs::copy(&program, folder.join(name)).unwrap();
    }
    let result = Command::new(folder.join("app.exe")).arg(examples).status().unwrap();
    let _ = fs::remove_dir_all(&folder);
    assert!(result.success());
}
