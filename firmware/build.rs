//! Puts the memory layout where the linker finds it.

use std::{env, fs, path::PathBuf};

/// Copies `memory.x` to the output folder.
fn main() {
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));

    fs::copy("memory.x", output.join("memory.x")).expect("the output folder is writable");
    println!("cargo::rustc-link-search={}", output.display());
    println!("cargo::rerun-if-changed=memory.x");
}
