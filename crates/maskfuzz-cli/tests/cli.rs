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

#[test]
fn replay_reproduces_findings_from_run() {
    // The synthetic vocabulary reliably triggers outlines-core's unescaped-key bug.
    let out = tmp("replay");
    let bin = env!("CARGO_BIN_EXE_maskfuzz");
    let run = Command::new(bin)
        .args(["run", "--engines", "outlines-core", "--walks", "40", "--schemas"])
        .arg(examples().join("escaped_keys.json"))
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(run.status.success());
    let jsonl = out.join("findings.jsonl");
    assert!(std::fs::metadata(&jsonl).unwrap().len() > 0, "expected at least one finding");
    let rp = Command::new(bin).arg("replay").arg(&jsonl).output().unwrap();
    let text = String::from_utf8_lossy(&rp.stdout);
    assert!(rp.status.success());
    assert!(text.contains("REPRODUCED") && text.contains("0 not reproduced"), "{text}");
}

#[test]
fn run_builtin_seeds_and_mutants() {
    let out = tmp("builtin");
    let o = Command::new(env!("CARGO_BIN_EXE_maskfuzz"))
        .args([
            "run",
            "--builtin",
            "--mutants",
            "1",
            "--walks",
            "1",
            "--engines",
            "llguidance",
            "--mode",
            "single",
            "--out",
        ])
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let err = String::from_utf8_lossy(&o.stderr);
    // 6 example files + 11 MCP tools = 17 seeds, doubled by one mutant each.
    assert!(err.contains("34 schemas selected"), "{err}");
}

#[test]
fn run_without_any_schema_source_fails() {
    let o = Command::new(env!("CARGO_BIN_EXE_maskfuzz")).args(["run", "--out"]).arg(tmp("none")).output().unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("no schemas selected"));
}
