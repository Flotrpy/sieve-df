//! Generic driver for engines that live in a Python subprocess. A bridge script speaks one
//! JSON object per line over stdin/stdout with the operations `init`, `compile`, `mask`,
//! `feed`, `fork`, `drop` (plus a `die` test hook). XGrammar and llama.cpp use it.
//!
//! If the process dies mid-call the engine reports `EngineError::Panic` (a crash finding)
//! and restarts the bridge on the next `compile`.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, bail, Context, Result};
use maskfuzz_core::{Engine, EngineError, FeedError, Session, TokenId, TokenSet};
use serde_json::{json, Value};

/// Interpreter used for bridges: `$MASKFUZZ_PYTHON`, else the repo `.venv`, else `python3`.
pub fn python_path() -> PathBuf {
    if let Ok(p) = std::env::var("MASKFUZZ_PYTHON") {
        return PathBuf::from(p);
    }
    let venv = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.venv/bin/python");
    if venv.exists() {
        return venv;
    }
    PathBuf::from("python3")
}

/// Everything that distinguishes one Python-hosted engine from another.
pub struct PySpec {
    pub name: &'static str,
    pub script: &'static str,
    /// The `init` request sent right after the process starts.
    pub init: Value,
    pub vocab_size: usize,
    pub eos: TokenId,
    /// Engines such as llama.cpp flag several end-of-generation tokens. When set, these
    /// special tokens are removed from every mask and EOS is added if any was allowed, so
    /// the mask follows MaskFuzz's "EOS means complete" convention.
    pub fold_into_eos: Vec<TokenId>,
}

enum CallError {
    /// The subprocess is gone (crash, abort, killed).
    Died(String),
    /// Bad protocol traffic.
    Protocol(String),
}

struct Bridge {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
    alive: bool,
    generation: u64,
    version: String,
}

impl Bridge {
    fn spawn(python: &PathBuf, script: &str, init: &Value, generation: u64) -> Result<Self> {
        let mut child = Command::new(python)
            .args(["-c", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("starting {}", python.display()))?;
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let tail = Arc::new(Mutex::new(VecDeque::new()));
        let stderr = child.stderr.take().unwrap();
        let t2 = Arc::clone(&tail);
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(|l| l.ok()) {
                let mut q = t2.lock().unwrap();
                q.push_back(line);
                if q.len() > 12 {
                    q.pop_front();
                }
            }
        });
        let mut b = Bridge { child, stdin, stdout, stderr_tail: tail, alive: true, generation, version: String::new() };
        let reply = b.call(init).map_err(|e| anyhow!("bridge failed to start: {}", describe(&e)))?;
        if reply["ok"] != true {
            bail!("bridge init failed: {}", reply["error"]);
        }
        b.version = reply["version"].as_str().unwrap_or("unknown").to_string();
        Ok(b)
    }

    fn tail(&self) -> String {
        // The stderr drain thread may lag slightly behind process exit.
        std::thread::sleep(std::time::Duration::from_millis(30));
        self.stderr_tail.lock().unwrap().iter().cloned().collect::<Vec<_>>().join(" | ")
    }

    fn call(&mut self, req: &Value) -> Result<Value, CallError> {
        if !self.alive {
            return Err(CallError::Died("bridge already dead".into()));
        }
        let mut line = req.to_string();
        line.push('\n');
        if self.stdin.write_all(line.as_bytes()).and_then(|_| self.stdin.flush()).is_err() {
            return Err(self.died());
        }
        let mut reply = String::new();
        match self.stdout.read_line(&mut reply) {
            Ok(0) | Err(_) => Err(self.died()),
            Ok(_) => serde_json::from_str(&reply).map_err(|e| CallError::Protocol(format!("bad reply {reply:?}: {e}"))),
        }
    }

    fn died(&mut self) -> CallError {
        self.alive = false;
        let status = self.child.wait().map(|s| s.to_string()).unwrap_or_else(|e| e.to_string());
        CallError::Died(format!("exit status {status}; stderr tail: {}", self.tail()))
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.stdin.write_all(b"{\"op\":\"quit\"}\n");
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn describe(e: &CallError) -> String {
    match e {
        CallError::Died(m) | CallError::Protocol(m) => m.clone(),
    }
}

struct Shared {
    spec: PySpec,
    python: PathBuf,
    bridge: Mutex<Bridge>,
}

/// An engine hosted by a Python bridge process.
pub struct PyEngine {
    shared: Arc<Shared>,
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if s.len() & 1 != 0 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

pub fn hex_encode(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

impl PyEngine {
    pub fn new(spec: PySpec) -> Result<Self> {
        let python = python_path();
        let bridge = Bridge::spawn(&python, spec.script, &spec.init, 0)?;
        Ok(Self { shared: Arc::new(Shared { spec, python, bridge: Mutex::new(bridge) }) })
    }

    /// Test hook: make the bridge process exit abruptly, as a native crash would.
    #[doc(hidden)]
    pub fn debug_kill_bridge(&self) {
        let mut b = self.shared.bridge.lock().unwrap();
        let _ = b.call(&json!({"op": "die"}));
    }
}

fn engine_err(phase: &str, e: CallError) -> EngineError {
    match e {
        CallError::Died(m) => EngineError::Panic(format!("bridge died during {phase}: {m}")),
        CallError::Protocol(m) => EngineError::Transport(m),
    }
}

impl Engine for PyEngine {
    fn name(&self) -> &str {
        self.shared.spec.name
    }

    fn version(&self) -> String {
        format!("{} {}", self.shared.spec.name, self.shared.bridge.lock().unwrap().version)
    }

    fn compile(&self, schema: &Value) -> Result<Box<dyn Session>, EngineError> {
        let mut b = self.shared.bridge.lock().unwrap();
        if !b.alive {
            // Restart after a crash so one bad schema does not end the whole run.
            let generation = b.generation + 1;
            *b = Bridge::spawn(&self.shared.python, self.shared.spec.script, &self.shared.spec.init, generation)
                .map_err(|e| EngineError::Transport(format!("{e:#}")))?;
        }
        let reply =
            b.call(&json!({"op": "compile", "schema": schema.to_string()})).map_err(|e| engine_err("compile", e))?;
        if reply["ok"] != true {
            return Err(EngineError::SchemaRejected(reply["error"].as_str().unwrap_or("unknown").to_string()));
        }
        let sid = reply["sid"].as_u64().ok_or_else(|| EngineError::Transport("compile reply without sid".into()))?;
        Ok(Box::new(PySession { shared: Arc::clone(&self.shared), sid, generation: b.generation }))
    }
}

struct PySession {
    shared: Arc<Shared>,
    sid: u64,
    generation: u64,
}

impl PySession {
    fn call(&self, req: Value) -> Result<Value, CallError> {
        let mut b = self.shared.bridge.lock().unwrap();
        if b.generation != self.generation {
            return Err(CallError::Protocol(
                "session belongs to a bridge process that has since been restarted".into(),
            ));
        }
        b.call(&req)
    }
}

impl Session for PySession {
    fn mask(&mut self) -> Result<TokenSet, EngineError> {
        let reply = self.call(json!({"op": "mask", "sid": self.sid})).map_err(|e| engine_err("mask", e))?;
        if reply["ok"] != true {
            return Err(EngineError::Mask(reply["error"].as_str().unwrap_or("unknown").to_string()));
        }
        let bytes = reply["mask_hex"]
            .as_str()
            .and_then(hex_decode)
            .ok_or_else(|| EngineError::Transport("bad mask_hex".into()))?;
        let words: Vec<u32> = bytes.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let spec = &self.shared.spec;
        let mut mask = TokenSet::from_u32_words(spec.vocab_size, &words);
        if !spec.fold_into_eos.is_empty() {
            let mut finished = mask.contains(spec.eos);
            for t in &spec.fold_into_eos {
                if mask.contains(*t) {
                    finished = true;
                    mask.remove(*t);
                }
            }
            if finished {
                mask.insert(spec.eos);
            }
        }
        Ok(mask)
    }

    fn feed(&mut self, token: TokenId) -> Result<(), FeedError> {
        let mut token = token;
        // Folded end-of-generation tokens are interchangeable with EOS; feed the engine's own.
        let spec = &self.shared.spec;
        if token == spec.eos && !spec.fold_into_eos.is_empty() {
            token = spec.fold_into_eos[0];
        }
        let reply = self.call(json!({"op": "feed", "sid": self.sid, "token": token})).map_err(|e| match e {
            CallError::Died(m) => FeedError::panic(format!("bridge died during feed: {m}")),
            CallError::Protocol(m) => FeedError::new(m),
        })?;
        if reply["ok"] == true {
            Ok(())
        } else {
            Err(FeedError::new(reply["error"].as_str().unwrap_or("unknown").to_string()))
        }
    }

    fn fork(&self) -> Result<Box<dyn Session>, EngineError> {
        let reply = self.call(json!({"op": "fork", "sid": self.sid})).map_err(|e| engine_err("fork", e))?;
        if reply["ok"] != true {
            return Err(EngineError::Transport(reply["error"].as_str().unwrap_or("fork failed").to_string()));
        }
        let sid = reply["sid"].as_u64().ok_or_else(|| EngineError::Transport("fork reply without sid".into()))?;
        Ok(Box::new(PySession { shared: Arc::clone(&self.shared), sid, generation: self.generation }))
    }
}

impl Drop for PySession {
    fn drop(&mut self) {
        // Best effort: release the matcher on the Python side.
        let _ = self.call(json!({"op": "drop", "sid": self.sid}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip() {
        assert_eq!(hex_decode(&hex_encode(b"\x00\xffab")), Some(b"\x00\xffab".to_vec()));
        assert_eq!(hex_decode("abc"), None);
        assert_eq!(hex_decode("zz"), None);
    }
}
