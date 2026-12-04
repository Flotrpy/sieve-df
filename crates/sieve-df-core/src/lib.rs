//! Core building blocks of sieve-df.

pub mod boundary;
pub mod completion;
pub mod confirm;
pub mod diff;
pub mod engine;
pub mod error;
pub mod features;
pub mod finding;
pub mod guard;
pub mod jsonlex;
pub mod minimize;
pub mod mock;
pub mod replay;
pub mod report;
pub mod shrink;
pub mod stats;
pub mod tokenizer;
pub mod tokenset;
pub mod validate;
pub mod walk;

pub use engine::{Engine, Session};
pub use error::{EngineError, FeedError};
pub use finding::{Finding, FindingKind};
pub use replay::{replay, Replay};
pub use tokenizer::Tokenizer;
pub use tokenset::TokenSet;
pub use walk::{walk, WalkConfig, WalkEnd, WalkResult};

/// Token identifier, matching the vocabulary of the loaded `tokenizer.json`.
pub type TokenId = u32;
