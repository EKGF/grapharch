//! Locate the lockfile whose resolved dependency versions are part of every
//! prepared book compiler job's digest: the workspace lockfile in a checkout,
//! the packaged lockfile of a published crate.
use std::{env, path::PathBuf};

fn main() {
    let manifest = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"),
    );
    let lockfile = manifest
        .ancestors()
        .map(|directory| directory.join("Cargo.lock"))
        .find(|path| path.is_file())
        .expect("a Cargo.lock beside or above the bookshelf crate");
    println!("cargo:rerun-if-changed={}", lockfile.display());
    println!(
        "cargo:rustc-env=GRAPHARCH_LOCKFILE={}",
        lockfile.display()
    );
}
