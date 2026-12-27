//! Puts the icon and the version into the program.

use std::env::var;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=../assets/icons/app.ico");
    let part = |name: &str| var(format!("CARGO_PKG_VERSION_{name}"));
    let numbers = format!("VERSION_NUMBERS={},{},{},0", part("MAJOR")?, part("MINOR")?, part("PATCH")?);
    let text = format!("VERSION_TEXT=\"{}\"", var("CARGO_PKG_VERSION")?);
    embed_resource::compile("app.rc", [numbers, text]).manifest_optional()?;
    Ok(())
}
