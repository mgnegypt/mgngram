//! Binary TL serialization, byte-for-byte the wire format Kurigram uses.
//!
//! Primitives follow Kurigram's `pyrogram.raw.core.primitives`: little-endian
//! `int`/`long`/`double`, `Bool` as its constructor id, `bytes`/`string` with
//! the TL length prefix and 4-byte alignment padding, and boxed `Vector` with
//! the `0x1cb5c415` constructor id. Bare `vector` (lowercase in the schema)
//! is a count followed by the elements, with no constructor id.

use std::fmt;

/// Constructor id of `boolFalse`.
pub const BOOL_FALSE_ID: u32 = 0xbc79_9737;
/// Constructor id of `boolTrue`.
pub const BOOL_TRUE_ID: u32 = 0x9972_75b5;
/// Constructor id of boxed `Vector`.
pub const VECTOR_ID: u32 = 0x1cb5_c415;
/// Maximum nesting depth accepted while deserializing TL values. Recursive
/// schema types such as `RichText` would otherwise let a small payload
/// overflow the stack.
pub const MAX_DEPTH: usize = 128;

/// A TL deserialization failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The input ended before the value was complete.
    UnexpectedEof,
    /// A constructor id that does not belong to the expected type.
    UnknownConstructor(u32),
    /// A `Bool` field whose id was neither `boolTrue` nor `boolFalse`.
    InvalidBool(u32),
    /// A `string` field that was not valid UTF-8.
    InvalidUtf8,
    /// Extra bytes remained after reading a complete value.
    TrailingBytes(usize),
    /// Nested values exceeded [`MAX_DEPTH`].
    MaxDepthExceeded,
    /// A vector element consumed no bytes, so the declared count cannot
    /// be trusted to terminate.
    NonAdvancingElement,
    /// A `bytes` length marker of 255, which TL reserves.
    InvalidBytesMarker,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnexpectedEof => write!(f, "unexpected end of TL data"),
            Error::UnknownConstructor(id) => write!(f, "unknown TL constructor id {id:#010x}"),
            Error::InvalidBool(id) => write!(f, "invalid TL Bool id {id:#010x}"),
            Error::InvalidUtf8 => write!(f, "TL string is not valid UTF-8"),
            Error::TrailingBytes(n) => write!(f, "{n} trailing bytes after TL value"),
            Error::MaxDepthExceeded => write!(f, "TL nesting deeper than {MAX_DEPTH} levels"),
            Error::NonAdvancingElement => {
                write!(f, "TL vector element consumed no bytes")
            }
            Error::InvalidBytesMarker => write!(f, "reserved TL bytes length marker 255"),
        }
    }
}

impl std::error::Error for Error {}

/// A cursor over TL bytes being deserialized.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> Reader<'a> {
    /// Creates a reader over `data`.
    #[must_use]
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            depth: 0,
        }
    }

    /// Current byte offset.
    #[must_use]
    pub fn position(&self) -> usize {
        self.pos
    }

    /// Enters one nesting level, rejecting values nested deeper than
    /// [`MAX_DEPTH`]. Pair every successful call with [`Reader::leave`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::MaxDepthExceeded`] past the depth cap.
    pub fn enter(&mut self) -> Result<(), Error> {
        if self.depth >= MAX_DEPTH {
            return Err(Error::MaxDepthExceeded);
        }
        self.depth += 1;
        Ok(())
    }

    /// Leaves one nesting level entered with [`Reader::enter`].
    pub fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// Bytes not yet consumed.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    /// Reads exactly `n` bytes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnexpectedEof`] when fewer than `n` bytes remain.
    pub fn read_exact(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let end = self.pos.checked_add(n).ok_or(Error::UnexpectedEof)?;
        let slice = self.data.get(self.pos..end).ok_or(Error::UnexpectedEof)?;
        self.pos = end;
        Ok(slice)
    }

    /// Reads every remaining byte. Used for TL `Object` fields, whose length
    /// is known from the enclosing `MTProto` message framing.
    pub fn read_rest(&mut self) -> &'a [u8] {
        let rest = &self.data[self.pos..];
        self.pos = self.data.len();
        rest
    }

    /// Reads a little-endian `u32` (constructor ids and flag words).
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnexpectedEof`] when fewer than 4 bytes remain.
    pub fn read_u32(&mut self) -> Result<u32, Error> {
        let bytes = self.read_exact(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

/// A value that can be written in TL binary form.
pub trait TlSerialize {
    /// Appends the TL encoding of `self` to `out`.
    fn serialize(&self, out: &mut Vec<u8>);

    /// Returns the TL encoding of `self`.
    fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.serialize(&mut out);
        out
    }
}

/// A value that can be read from TL binary form.
pub trait TlDeserialize: Sized {
    /// Reads one value from `reader`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] when the bytes are incomplete or invalid.
    fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error>;

    /// Reads one value from `bytes`, requiring it to consume all of them.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] when the bytes are incomplete, invalid, or have
    /// trailing bytes after the value.
    fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let mut reader = Reader::new(bytes);
        let value = Self::deserialize(&mut reader)?;
        if reader.remaining() > 0 {
            return Err(Error::TrailingBytes(reader.remaining()));
        }
        Ok(value)
    }
}

/// A TL function: a serializable request with a typed response, mirroring
/// Kurigram's raw function classes and their `ReturnType`.
pub trait TlFunction: TlSerialize {
    /// The function's constructor id.
    const ID: u32;
    /// The type the server returns for this function.
    type Response: TlDeserialize;
}

/// A raw nested TL object kept as bytes, for schema fields of type `Object`
/// such as `rpc_result.result`. The bytes are the object's own TL encoding.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawObject(pub Vec<u8>);

impl TlSerialize for RawObject {
    fn serialize(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.0);
    }
}

impl TlDeserialize for RawObject {
    fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self(reader.read_rest().to_vec()))
    }
}

/// Writes a TL `bytes` value: length prefix, payload, alignment padding.
///
/// # Panics
///
/// Panics when `value` is longer than `0xffffff` bytes, the most the
/// 3-byte TL length can carry; truncating it would corrupt the stream.
pub fn write_bytes(out: &mut Vec<u8>, value: &[u8]) {
    assert!(
        value.len() <= 0x00ff_ffff,
        "TL bytes value longer than 0xffffff bytes cannot be encoded"
    );
    let length = value.len();
    if length <= 253 {
        #[allow(clippy::cast_possible_truncation)]
        out.push(length as u8);
        out.extend_from_slice(value);
        out.resize(out.len() + (4 - (length + 1) % 4) % 4, 0);
    } else {
        out.push(254);
        #[allow(clippy::cast_possible_truncation)]
        out.extend_from_slice(&(length as u32).to_le_bytes()[..3]);
        out.extend_from_slice(value);
        out.resize(out.len() + (4 - length % 4) % 4, 0);
    }
}

/// Reads a TL `bytes` value.
///
/// # Errors
///
/// Returns [`Error::UnexpectedEof`] when the input is truncated.
pub fn read_bytes(reader: &mut Reader<'_>) -> Result<Vec<u8>, Error> {
    let first = reader.read_exact(1)?[0];
    if first == 255 {
        return Err(Error::InvalidBytesMarker);
    }
    let (length, padding) = if first == 254 {
        let raw = reader.read_exact(3)?;
        let length = usize::from(raw[0]) | usize::from(raw[1]) << 8 | usize::from(raw[2]) << 16;
        (length, (4 - length % 4) % 4)
    } else {
        let length = usize::from(first);
        (length, (4 - (length + 1) % 4) % 4)
    };
    let value = reader.read_exact(length)?.to_vec();
    reader.read_exact(padding)?;
    Ok(value)
}

/// Writes a bare TL `vector`: element count, then the elements.
pub fn write_bare_vector<T: TlSerialize>(out: &mut Vec<u8>, values: &[T]) {
    #[allow(clippy::cast_possible_truncation)]
    out.extend_from_slice(&(values.len() as u32).to_le_bytes());
    for value in values {
        value.serialize(out);
    }
}

/// Reads a bare TL `vector`.
///
/// # Errors
///
/// Returns [`Error`] when the input is truncated or an element is invalid.
pub fn read_bare_vector<T: TlDeserialize>(reader: &mut Reader<'_>) -> Result<Vec<T>, Error> {
    let count = reader.read_u32()? as usize;
    let mut values = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let before = reader.position();
        values.push(T::deserialize(reader)?);
        if reader.position() == before {
            return Err(Error::NonAdvancingElement);
        }
    }
    Ok(values)
}

macro_rules! impl_int {
    ($ty:ty, $size:expr) => {
        impl TlSerialize for $ty {
            fn serialize(&self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_le_bytes());
            }
        }
        impl TlDeserialize for $ty {
            fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error> {
                let bytes = reader.read_exact($size)?;
                let mut raw = [0u8; $size];
                raw.copy_from_slice(bytes);
                Ok(Self::from_le_bytes(raw))
            }
        }
    };
}

impl_int!(i32, 4);
impl_int!(i64, 8);
impl_int!(f64, 8);
macro_rules! impl_array {
    ($size:expr) => {
        impl TlSerialize for [u8; $size] {
            fn serialize(&self, out: &mut Vec<u8>) {
                out.extend_from_slice(self);
            }
        }
        impl TlDeserialize for [u8; $size] {
            fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error> {
                let mut raw = [0u8; $size];
                raw.copy_from_slice(reader.read_exact($size)?);
                Ok(raw)
            }
        }
    };
}

impl_array!(16);
impl_array!(32);

impl TlSerialize for bool {
    fn serialize(&self, out: &mut Vec<u8>) {
        let id = if *self { BOOL_TRUE_ID } else { BOOL_FALSE_ID };
        out.extend_from_slice(&id.to_le_bytes());
    }
}

impl TlDeserialize for bool {
    fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error> {
        match reader.read_u32()? {
            BOOL_TRUE_ID => Ok(true),
            BOOL_FALSE_ID => Ok(false),
            other => Err(Error::InvalidBool(other)),
        }
    }
}

impl TlSerialize for String {
    fn serialize(&self, out: &mut Vec<u8>) {
        write_bytes(out, self.as_bytes());
    }
}

impl TlDeserialize for String {
    fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error> {
        String::from_utf8(read_bytes(reader)?).map_err(|_| Error::InvalidUtf8)
    }
}

impl<T: TlSerialize> TlSerialize for Vec<T> {
    fn serialize(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&VECTOR_ID.to_le_bytes());
        write_bare_vector(out, self);
    }
}

impl<T: TlDeserialize> TlDeserialize for Vec<T> {
    fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error> {
        let id = reader.read_u32()?;
        if id != VECTOR_ID {
            return Err(Error::UnknownConstructor(id));
        }
        read_bare_vector(reader)
    }
}

impl<T: TlSerialize> TlSerialize for Box<T> {
    fn serialize(&self, out: &mut Vec<u8>) {
        (**self).serialize(out);
    }
}

impl<T: TlDeserialize> TlDeserialize for Box<T> {
    fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error> {
        reader.enter()?;
        let value = T::deserialize(reader);
        reader.leave();
        Ok(Box::new(value?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primitives_match_kurigram_wire_format() {
        assert_eq!(1i32.to_bytes(), [1, 0, 0, 0]);
        assert_eq!((-2i64).to_bytes(), [254, 255, 255, 255, 255, 255, 255, 255]);
        assert_eq!(true.to_bytes(), BOOL_TRUE_ID.to_le_bytes());
        assert_eq!(false.to_bytes(), BOOL_FALSE_ID.to_le_bytes());
        assert_eq!(1.5f64.to_bytes(), 1.5f64.to_le_bytes());
    }

    #[test]
    fn bytes_padding_matches_tl_rules() {
        // Short form: 1 length byte + payload, padded to a multiple of 4.
        assert_eq!(write_and_read(&[]), [0, 0, 0, 0]);
        assert_eq!(write_and_read(&[9]), [1, 9, 0, 0]);
        assert_eq!(write_and_read(&[9, 9]), [2, 9, 9, 0]);
        assert_eq!(write_and_read(&[9, 9, 9]), [3, 9, 9, 9]);
        assert_eq!(write_and_read(&[9, 9, 9, 9]), [4, 9, 9, 9, 9, 0, 0, 0]);
        // Long form from 254 bytes: 254 marker + 3 length bytes.
        let long = vec![7u8; 254];
        let mut out = Vec::new();
        write_bytes(&mut out, &long);
        assert_eq!(&out[..4], &[254, 254, 0, 0]);
        assert_eq!(out.len(), 4 + 254 + 2);
        let mut reader = Reader::new(&out);
        assert_eq!(read_bytes(&mut reader).unwrap(), long);
        assert_eq!(reader.remaining(), 0);
    }

    fn write_and_read(value: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        write_bytes(&mut out, value);
        let mut reader = Reader::new(&out);
        assert_eq!(read_bytes(&mut reader).unwrap(), value);
        out
    }

    #[test]
    fn string_and_vector_roundtrip() {
        let text = "محمود".to_owned();
        assert_eq!(String::from_bytes(&text.to_bytes()).unwrap(), text);

        let numbers = vec![1i32, 2, 3];
        let bytes = numbers.to_bytes();
        assert_eq!(&bytes[..4], &VECTOR_ID.to_le_bytes());
        assert_eq!(Vec::<i32>::from_bytes(&bytes).unwrap(), numbers);

        let mut bare = Vec::new();
        write_bare_vector(&mut bare, &numbers);
        assert_eq!(&bare[..4], &3u32.to_le_bytes());
        let mut reader = Reader::new(&bare);
        assert_eq!(read_bare_vector::<i32>(&mut reader).unwrap(), numbers);
    }

    #[test]
    fn read_bytes_rejects_reserved_255_marker() {
        let mut data = vec![255u8];
        data.extend_from_slice(&[1u8; 255]);
        data.push(0);
        let mut reader = Reader::new(&data);
        assert!(read_bytes(&mut reader).is_err());
    }

    #[test]
    fn bare_vector_rejects_zero_byte_elements() {
        let mut data = 1000u32.to_le_bytes().to_vec();
        data.extend_from_slice(&[0u8; 4]);
        let mut reader = Reader::new(&data);
        assert!(read_bare_vector::<RawObject>(&mut reader).is_err());
    }

    #[test]
    #[should_panic(expected = "TL bytes value longer than 0xffffff")]
    fn write_bytes_rejects_oversized_value() {
        let value = vec![0u8; 0x0100_0000];
        let mut out = Vec::new();
        write_bytes(&mut out, &value);
    }

    #[test]
    fn invalid_inputs_are_rejected() {
        assert_eq!(i32::from_bytes(&[1, 2]), Err(Error::UnexpectedEof));
        assert_eq!(
            bool::from_bytes(&123u32.to_le_bytes()),
            Err(Error::InvalidBool(123))
        );
        assert_eq!(
            Vec::<i32>::from_bytes(&123u32.to_le_bytes()),
            Err(Error::UnknownConstructor(123))
        );
        assert_eq!(
            i32::from_bytes(&[1, 0, 0, 0, 9]),
            Err(Error::TrailingBytes(1))
        );
    }
}
