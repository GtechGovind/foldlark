//! Puts the manifest into the program, so that windows of other programs are sharp and look current.

use std::path::Path;

fn main() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("shell-host.manifest");
    println!("cargo:rerun-if-changed=shell-host.manifest");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", manifest.display());
}
