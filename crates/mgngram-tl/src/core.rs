// Hand-written TL core objects that Kurigram also parses manually:
// FutureSalt/FutureSalts, Message, MsgContainer, and GzipPacked. Their wire
// formats mirror pyrogram.raw.core exactly.

use crate::ser::{Error, RawObject, Reader, TlDeserialize, TlSerialize, read_bytes, write_bytes};

/// One future salt, as carried inside [`FutureSalts`] with no constructor id.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FutureSalt {
    /// Unix time from which the salt is valid.
    pub valid_since: i32,
    /// Unix time until which the salt is valid.
    pub valid_until: i32,
    /// The salt value.
    pub salt: i64,
}

impl TlSerialize for FutureSalt {
    fn serialize(&self, out: &mut Vec<u8>) {
        self.valid_since.serialize(out);
        self.valid_until.serialize(out);
        self.salt.serialize(out);
    }
}

impl TlDeserialize for FutureSalt {
    fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            valid_since: i32::deserialize(reader)?,
            valid_until: i32::deserialize(reader)?,
            salt: i64::deserialize(reader)?,
        })
    }
}

/// TL `future_salts#ae500895`, the response to `get_future_salts`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FutureSalts {
    /// The request message id this answers.
    pub req_msg_id: i64,
    /// Server time when the salts were issued.
    pub now: i32,
    /// The salts, as a bare vector with no constructor id.
    pub salts: Vec<FutureSalt>,
}

impl FutureSalts {
    /// Constructor id of `future_salts`.
    pub const ID: u32 = 0xae50_0895;
}

impl TlSerialize for FutureSalts {
    fn serialize(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&Self::ID.to_le_bytes());
        self.req_msg_id.serialize(out);
        self.now.serialize(out);
        #[allow(clippy::cast_possible_truncation)]
        out.extend_from_slice(&(self.salts.len() as u32).to_le_bytes());
        for salt in &self.salts {
            salt.serialize(out);
        }
    }
}

impl TlDeserialize for FutureSalts {
    fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error> {
        let id = reader.read_u32()?;
        if id != Self::ID {
            return Err(Error::UnknownConstructor(id));
        }
        let req_msg_id = i64::deserialize(reader)?;
        let now = i32::deserialize(reader)?;
        let count = reader.read_u32()? as usize;
        let mut salts = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            let before = reader.position();
            salts.push(FutureSalt::deserialize(reader)?);
            if reader.position() == before {
                return Err(Error::NonAdvancingElement);
            }
        }
        Ok(Self {
            req_msg_id,
            now,
            salts,
        })
    }
}

/// One `MTProto` message inside a [`MsgContainer`], with no constructor id of
/// its own on the wire. The body is kept as raw TL bytes; decoding it into a
/// typed object is the session layer's job.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    /// Message id.
    pub msg_id: i64,
    /// Sequence number.
    pub seq_no: i32,
    /// The message body as raw TL bytes.
    pub body: RawObject,
}

impl Message {
    /// Constructor id Kurigram assigns to `message`.
    pub const ID: u32 = 0x5bb8_e511;
}

impl TlSerialize for Message {
    fn serialize(&self, out: &mut Vec<u8>) {
        self.msg_id.serialize(out);
        self.seq_no.serialize(out);
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        (self.body.0.len() as i32).serialize(out);
        out.extend_from_slice(&self.body.0);
    }
}

impl TlDeserialize for Message {
    fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error> {
        let msg_id = i64::deserialize(reader)?;
        let seq_no = i32::deserialize(reader)?;
        let length = i32::deserialize(reader)?;
        let length = usize::try_from(length).map_err(|_| Error::UnexpectedEof)?;
        let body = RawObject(reader.read_exact(length)?.to_vec());
        Ok(Self {
            msg_id,
            seq_no,
            body,
        })
    }
}

/// TL `msg_container#73f1f8dc`: a bare vector of [`Message`]s.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MsgContainer {
    /// The contained messages.
    pub messages: Vec<Message>,
}

impl MsgContainer {
    /// Constructor id of `msg_container`.
    pub const ID: u32 = 0x73f1_f8dc;
}

impl TlSerialize for MsgContainer {
    fn serialize(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&Self::ID.to_le_bytes());
        #[allow(clippy::cast_possible_truncation)]
        out.extend_from_slice(&(self.messages.len() as u32).to_le_bytes());
        for message in &self.messages {
            message.serialize(out);
        }
    }
}

impl TlDeserialize for MsgContainer {
    fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error> {
        let id = reader.read_u32()?;
        if id != Self::ID {
            return Err(Error::UnknownConstructor(id));
        }
        let count = reader.read_u32()? as usize;
        let mut messages = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            let before = reader.position();
            messages.push(Message::deserialize(reader)?);
            if reader.position() == before {
                return Err(Error::NonAdvancingElement);
            }
        }
        Ok(Self { messages })
    }
}

/// TL `gzip_packed#3072cfa1`. The payload is the gzip-compressed TL encoding
/// of the wrapped object, kept compressed here; the session layer inflates
/// it, as Kurigram's reader returns the inner object directly.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GzipPacked {
    /// Gzip-compressed TL bytes of the wrapped object.
    pub packed_data: Vec<u8>,
}

impl GzipPacked {
    /// Constructor id of `gzip_packed`.
    pub const ID: u32 = 0x3072_cfa1;
}

impl TlSerialize for GzipPacked {
    fn serialize(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&Self::ID.to_le_bytes());
        write_bytes(out, &self.packed_data);
    }
}

impl TlDeserialize for GzipPacked {
    fn deserialize(reader: &mut Reader<'_>) -> Result<Self, Error> {
        let id = reader.read_u32()?;
        if id != Self::ID {
            return Err(Error::UnknownConstructor(id));
        }
        Ok(Self {
            packed_data: read_bytes(reader)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_objects_roundtrip() {
        let salts = FutureSalts {
            req_msg_id: 42,
            now: 1_700_000_000,
            salts: vec![FutureSalt {
                valid_since: 1,
                valid_until: 2,
                salt: 3,
            }],
        };
        assert_eq!(FutureSalts::from_bytes(&salts.to_bytes()).unwrap(), salts);

        let container = MsgContainer {
            messages: vec![Message {
                msg_id: 7,
                seq_no: 1,
                body: RawObject(vec![1, 0, 0, 0]),
            }],
        };
        assert_eq!(
            MsgContainer::from_bytes(&container.to_bytes()).unwrap(),
            container
        );

        let packed = GzipPacked {
            packed_data: vec![31, 139, 8, 0],
        };
        assert_eq!(GzipPacked::from_bytes(&packed.to_bytes()).unwrap(), packed);
    }
}
