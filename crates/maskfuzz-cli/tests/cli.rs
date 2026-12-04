use std::path::PathBuf;
use std::process::Command;

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/schemas")
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("maskfuzz-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn run_on_examples_with_synthetic_vocab() {
    let out = tmp("run");
    let o = Command::new(env!("CARGO_BIN_EXE_maskfuzz"))
        .args(["run", "--walks", "3", "--schemas"])
        .arg(examples())
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(stdout.contains("llguidance") && stdout.contains("outlines-core"), "{stdout}");
    assert!(out.join("findings.jsonl").exists());
}

#[test]
fn unknown_engine_fails_with_a_clear_message() {
    let o = Command::new(env!("CARGO_BIN_EXE_maskfuzz"))
        .args(["run", "--engines", "nope", "--schemas"])
        .arg(examples())
        .arg("--out")
        .arg(tmp("bad"))
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("unknown engine"));
}
