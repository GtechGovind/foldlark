//! Makes Windows look for libraries only in its own folder, from the very first one on. Otherwise a file that
//! any program put beside the helper could run with admin rights.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
}
