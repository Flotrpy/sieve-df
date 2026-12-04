//! Core building blocks of MaskFuzz.

pub mod error;

pub use error::{EngineError, FeedError};

/// Token identifier, matching the vocabulary of the loaded `tokenizer.json`.
pub type TokenId = u32;
