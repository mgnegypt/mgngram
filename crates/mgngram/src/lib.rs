//! MGNGRAM: Kurigram rewritten in Rust.
//!
//! This is a from-scratch Rust reimplementation of Kurigram (the Telegram
//! `MTProto` client library), aiming for literal feature parity with the
//! Python original: the same client, methods, types, handlers, filters,
//! enums, session, storage, parser, and raw TL surface.
//!
//! The work is tracked item by item in `docs/PARITY.md` in the repository.
//! Nothing is claimed done there until its Rust equivalent is implemented
//! and tested.

pub mod client;
pub mod connection;
pub mod crypto;
pub mod dispatcher;
pub mod enums;
pub mod errors;
pub mod file_id;
pub mod filters;
pub mod handlers;
pub mod parser;
pub mod session;
pub mod storage;
pub mod types;
pub mod updates;

pub use mgngram_tl as tl;

/// TL layer this build targets.
pub const LAYER: u32 = 237;

/// Kurigram upstream commit this rewrite mirrors.
pub const UPSTREAM_COMMIT: &str = "778ab4d";

/// Kurigram upstream version this rewrite mirrors.
pub const UPSTREAM_VERSION: &str = "2.2.28";
