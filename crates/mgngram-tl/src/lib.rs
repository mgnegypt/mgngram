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
    BOOL_FALSE_ID, BOOL_TRUE_ID, Error, MAX_DEPTH, RawObject, Reader, TlDeserialize, TlFunction,
    TlSerialize, VECTOR_ID,
};

/// Every TL type and function generated from the vendored schemas.
#[allow(clippy::all, clippy::pedantic, non_snake_case)]
pub mod generated {
    include!(concat!(env!("OUT_DIR"), "/generated.rs"));
}

#[cfg(test)]
mod tests {
    use super::generated::types::RichText;
    use super::ser::TlDeserialize;

    #[test]
    fn deeply_nested_rich_text_is_rejected() {
        // textBold#6724abc4 wrapping itself 200 times, then textEmpty.
        let mut data = Vec::new();
        for _ in 0..200 {
            data.extend_from_slice(&0x6724_abc4u32.to_le_bytes());
        }
        data.extend_from_slice(&0xdc3d_824fu32.to_le_bytes());
        assert!(RichText::from_bytes(&data).is_err());
    }
}
