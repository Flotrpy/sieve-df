#![no_main]
use libfuzzer_sys::fuzz_target;
use maskfuzz_fuzz::{with_env, FuzzCase};

fuzz_target!(|case: FuzzCase| {
    with_env(|e| e.run_schema(&case.schema(), case.walk_seed, case.steps()));
});
