#![no_main]
use libfuzzer_sys::fuzz_target;
use sieve_df_fuzz::with_env;

// Raw bytes as a JSON schema: hunts for panics in schema compilation and the first steps of decoding.
fuzz_target!(|data: &[u8]| {
    if let Ok(schema) = serde_json::from_slice::<serde_json::Value>(data) {
        if schema.is_object() {
            with_env(|e| e.run_schema(&schema, 1, 24));
        }
    }
});
