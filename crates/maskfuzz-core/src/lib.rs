//! Core building blocks of MaskFuzz.

pub mod boundary;
pub mod engine;
pub mod error;
pub mod finding;
pub mod mock;
pub mod tokenizer;
pub mod tokenset;

pub use engine::{Engine, Session};
pub use error::{EngineError, FeedError};
pub use finding::{Finding, FindingKind};
pub use tokenizer::Tokenizer;
pub use tokenset::TokenSet;

/// Token identifier, matching the vocabulary of the loaded `tokenizer.json`.
pub type TokenId = u32;
