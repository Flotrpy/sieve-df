//! Core building blocks of MaskFuzz.

pub mod error;
pub mod tokenset;

pub use error::{EngineError, FeedError};
pub use tokenset::TokenSet;

/// Token identifier, matching the vocabulary of the loaded `tokenizer.json`.
pub type TokenId = u32;
