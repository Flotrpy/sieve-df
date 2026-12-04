//! Expose the resolved versions of the linked engine crates (from the workspace
//! `Cargo.lock`) so reports and issue drafts can say exactly what was tested.

use std::path::PathBuf;

fn locked_version(lock: &str, name: &str) -> String {
    let mut lines = lock.lines();
    while let Some(l) = lines.next() {
        if l.trim() == format!("name = \"{name}\"") {
            if let Some(v) = lines.next() {
                return v.trim().trim_start_matches("version = ").trim_matches('"').to_string();
            }
        }
    }
    "unknown".to_string()
}

fn main() {
    let lock_path = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../Cargo.lock");
    println!("cargo:rerun-if-changed={}", lock_path.display());
    let lock = std::fs::read_to_string(&lock_path).unwrap_or_default();
    for (env, krate) in [("MASKFUZZ_LLGUIDANCE_VERSION", "llguidance"), ("MASKFUZZ_OUTLINES_VERSION", "outlines-core")]
    {
        println!("cargo:rustc-env={env}={}", locked_version(&lock, krate));
    }
}
