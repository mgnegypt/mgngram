//! TL schema parsing, code generation, and binary serialization for MGNGRAM.
//!
//! The vendored schema files under `schema/` come from Kurigram upstream
//! commit `778ab4d` (TL layer 237). At build time every constructor and
//! function in those schemas is generated into [`generated`]: type
//! constructors as enum variants, functions as structs with typed responses,
//! mirroring Kurigram's `pyrogram.raw` surface.

pub mod codegen;
pub mod core;
pub mod schema;
pub mod ser;

pub use schema::{Constructor, Param, ParseError, Schema};
pub use ser::{
    BOOL_FALSE_ID, BOOL_TRUE_ID, Error, RawObject, Reader, TlDeserialize, TlFunction, TlSerialize,
    VECTOR_ID,
};

/// Every TL type and function generated from the vendored schemas.
#[allow(clippy::all, clippy::pedantic, non_snake_case)]
pub mod generated {
    include!(concat!(env!("OUT_DIR"), "/generated.rs"));
}
