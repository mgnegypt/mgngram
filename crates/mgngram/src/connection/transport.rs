// TCP transports, mirroring Kurigram's `pyrogram.connection.transport.tcp`
// classes: abridged, intermediate, intermediate padded, full, and the two
// obfuscated variants, plus MTProxy obfuscated2 over abridged/padded framing.

use std::io;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

use sha2::{Digest, Sha256};

use super::proxy::{CONNECT_TIMEOUT, Proxy, connect_via_proxy};
use crate::crypto::aes::Ctr256;
use crate::crypto::faketls;

/// Largest packet accepted from the network. Telegram packets are far
/// smaller; anything larger is a hostile or broken peer, and trusting the
/// length header would let four crafted bytes force a multi-gigabyte
/// allocation.
const MAX_PACKET_SIZE: usize = 16 * 1024 * 1024;

fn check_packet_length(length: usize) -> io::Result<()> {
    if length > MAX_PACKET_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "packet length exceeds maximum",
        ));
    }
    Ok(())
}

/// Which packet framing a transport speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportKind {
    /// Abridged: `0xef` marker, length in 4-byte words.
    Abridged,
    /// Intermediate: `0xeeeeeeee` marker, 4-byte length.
    Intermediate,
    /// Intermediate padded: `0xdddddddd` marker, length, random padding.
    IntermediatePadded,
    /// Full: length, sequence number, payload, CRC32.
    Full,
    /// Abridged over the obfuscated2 handshake (no secret).
    AbridgedObfuscated,
    /// Intermediate over the obfuscated2 handshake (no secret).
    IntermediateObfuscated,
}

const ABRIDGED_TAG: [u8; 4] = [0xef, 0xef, 0xef, 0xef];
const INTERMEDIATE_TAG: [u8; 4] = [0xee, 0xee, 0xee, 0xee];
const PADDED_TAG: [u8; 4] = [0xdd, 0xdd, 0xdd, 0xdd];

const RESERVED_PREFIXES: [&[u8; 4]; 7] = [
    b"HEAD",
    b"POST",
    b"GET ",
    b"OPTI",
    &[0xdd, 0xdd, 0xdd, 0xdd],
    &[0xee, 0xee, 0xee, 0xee],
    &[0x16, 0x03, 0x01, 0x02],
];

/// A connected TCP transport speaking one `MTProto` packet framing.
pub struct TcpTransport {
    sender: TcpTransportSender,
    receiver: TcpTransportReceiver,
}

/// The sending half of a split transport. Sending never blocks on a
/// concurrent receive, mirroring Kurigram's separate reader/writer tasks.
pub struct TcpTransportSender {
    stream: OwnedWriteHalf,
    kind: TransportKind,
    seq_no: u32,
    encrypt: Option<Ctr256>,
    fake_tls: Option<FakeTlsSend>,
}

/// The receiving half of a split transport.
pub struct TcpTransportReceiver {
    stream: OwnedReadHalf,
    kind: TransportKind,
    decrypt: Option<Ctr256>,
    fake_tls_buffer: Option<Vec<u8>>,
}

/// The sending side of the fake-TLS record layer.
struct FakeTlsSend {
    prologue: Vec<u8>,
    sent_change_cipher_spec: bool,
}

// The TLS record layer an ee-prefixed MTProxy speaks after its greeting:
// the obfuscated2 stream cut into application-data records.
const APPLICATION_DATA_PREFIX: [u8; 3] = [0x17, 0x03, 0x03];
const CHANGE_CIPHER_SPEC: [u8; 6] = [0x14, 0x03, 0x03, 0x00, 0x01, 0x01];
const MAX_RECORD_PAYLOAD: usize = 2878;

impl FakeTlsSend {
    fn wrap(&mut self, data: &[u8]) -> Vec<u8> {
        let mut payload = std::mem::take(&mut self.prologue);
        payload.extend_from_slice(data);
        let mut wire = Vec::new();
        if !self.sent_change_cipher_spec {
            self.sent_change_cipher_spec = true;
            wire.extend_from_slice(&CHANGE_CIPHER_SPEC);
        }
        for chunk in payload.chunks(MAX_RECORD_PAYLOAD) {
            wire.extend_from_slice(&APPLICATION_DATA_PREFIX);
            #[allow(clippy::cast_possible_truncation)]
            wire.extend_from_slice(&(chunk.len() as u16).to_be_bytes());
            wire.extend_from_slice(chunk);
        }
        wire
    }
}

impl TcpTransport {
    /// Connects to `destination` with the given framing, optionally through
    /// a proxy. With an `MTProxy` proxy the framing is chosen by the secret
    /// (bare secret: abridged, `0xdd` secret: intermediate padded) and
    /// `dc_id` is embedded in the obfuscated2 header, as Kurigram does.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when connecting or handshaking fails.
    ///
    /// # Panics
    ///
    /// Panics if the operating system random source fails.
    #[allow(clippy::too_many_lines)]
    pub async fn connect(
        destination: (&str, u16),
        kind: TransportKind,
        proxy: Option<&Proxy>,
        dc_id: i16,
    ) -> io::Result<Self> {
        // One bound for the whole attempt: TCP connect, proxy or
        // fake-TLS handshake, and the framing marker write. A stalled
        // peer must not hang connect() forever (issue #25).
        tokio::time::timeout(
            CONNECT_TIMEOUT,
            Self::connect_inner(destination, kind, proxy, dc_id),
        )
        .await
        .map_err(|_| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                format!("transport connect timed out after {CONNECT_TIMEOUT:?}"),
            )
        })?
    }

    #[allow(clippy::too_many_lines)]
    async fn connect_inner(
        destination: (&str, u16),
        kind: TransportKind,
        proxy: Option<&Proxy>,
        dc_id: i16,
    ) -> io::Result<Self> {
        if let Some(Proxy::MtProxy {
            hostname,
            port,
            secret,
        }) = proxy
        {
            let mut stream = TcpStream::connect((hostname.as_str(), *port)).await?;
            let (framing, tag, bare_secret, domain) = if secret.len() >= 17 && secret[0] == 0xdd {
                (
                    TransportKind::IntermediatePadded,
                    PADDED_TAG,
                    &secret[1..17],
                    None,
                )
            } else if secret.len() > 17 && secret[0] == 0xee {
                let domain = String::from_utf8_lossy(&secret[17..]).into_owned();
                (
                    TransportKind::IntermediatePadded,
                    PADDED_TAG,
                    &secret[1..17],
                    Some(domain),
                )
            } else if secret.len() == 16 {
                (TransportKind::Abridged, ABRIDGED_TAG, &secret[..], None)
            } else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "MTProxy secret must be 16 bytes, or 0xdd/0xee-prefixed",
                ));
            };
            let (header, encrypt, decrypt) = obfuscated2_header(Some(bare_secret), tag, dc_id);
            let fake_tls = if let Some(domain) = domain {
                greet_fake_tls_proxy_with_timeout(
                    &mut stream,
                    &domain,
                    bare_secret,
                    CONNECT_TIMEOUT,
                )
                .await?;
                Some(FakeTlsSend {
                    prologue: header.to_vec(),
                    sent_change_cipher_spec: false,
                })
            } else {
                stream.write_all(&header).await?;
                None
            };
            let has_fake_tls = fake_tls.is_some();
            let (read_half, write_half) = stream.into_split();
            return Ok(Self {
                sender: TcpTransportSender {
                    stream: write_half,
                    kind: framing,
                    seq_no: 0,
                    encrypt: Some(encrypt),
                    fake_tls,
                },
                receiver: TcpTransportReceiver {
                    stream: read_half,
                    kind: framing,
                    decrypt: Some(decrypt),
                    fake_tls_buffer: has_fake_tls.then(Vec::new),
                },
            });
        }

        let mut stream = match proxy {
            Some(proxy) => connect_via_proxy(proxy, destination).await?,
            None => TcpStream::connect(destination).await?,
        };

        let (encrypt, decrypt) = match kind {
            TransportKind::Abridged => {
                stream.write_all(&[0xef]).await?;
                (None, None)
            }
            TransportKind::Intermediate => {
                stream.write_all(&INTERMEDIATE_TAG).await?;
                (None, None)
            }
            TransportKind::IntermediatePadded => {
                stream.write_all(&PADDED_TAG).await?;
                (None, None)
            }
            TransportKind::Full => (None, None),
            TransportKind::AbridgedObfuscated => {
                let (header, encrypt, decrypt) = obfuscated2_header(None, ABRIDGED_TAG, 0);
                stream.write_all(&header).await?;
                (Some(encrypt), Some(decrypt))
            }
            TransportKind::IntermediateObfuscated => {
                let (header, encrypt, decrypt) = obfuscated2_header(None, INTERMEDIATE_TAG, 0);
                stream.write_all(&header).await?;
                (Some(encrypt), Some(decrypt))
            }
        };

        let (read_half, write_half) = stream.into_split();
        Ok(Self {
            sender: TcpTransportSender {
                stream: write_half,
                kind,
                seq_no: 0,
                encrypt,
                fake_tls: None,
            },
            receiver: TcpTransportReceiver {
                stream: read_half,
                kind,
                decrypt,
                fake_tls_buffer: None,
            },
        })
    }

    /// The framing this transport speaks.
    #[must_use]
    pub fn kind(&self) -> TransportKind {
        self.sender.kind
    }

    /// Splits into independent sending and receiving halves so a session
    /// can send while its receive loop is parked on a read.
    #[must_use]
    pub fn split(self) -> (TcpTransportSender, TcpTransportReceiver) {
        (self.sender, self.receiver)
    }

    /// Sends one packet.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when writing fails.
    ///
    /// # Panics
    ///
    /// Panics if the operating system random source fails (padded framing).
    pub async fn send(&mut self, data: &[u8]) -> io::Result<()> {
        self.sender.send(data).await
    }

    /// Receives one packet, or `None` when the connection closed cleanly.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when reading fails or the framing is invalid.
    pub async fn recv(&mut self) -> io::Result<Option<Vec<u8>>> {
        self.receiver.recv().await
    }
}

impl TcpTransportSender {
    /// Sends one packet.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when writing fails.
    ///
    /// # Panics
    ///
    /// Panics if the operating system random source fails (padded framing).
    pub async fn send(&mut self, data: &[u8]) -> io::Result<()> {
        let packet = frame_packet(self.kind, data, &mut self.seq_no)?;
        let packet = match &mut self.encrypt {
            Some(cipher) => cipher.process(&packet),
            None => packet,
        };
        let packet = match &mut self.fake_tls {
            Some(records) => records.wrap(&packet),
            None => packet,
        };
        self.stream.write_all(&packet).await
    }
}

impl TcpTransportReceiver {
    /// Receives one packet, or `None` when the connection closed cleanly.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when reading fails or the framing is invalid.
    pub async fn recv(&mut self) -> io::Result<Option<Vec<u8>>> {
        match self.kind {
            TransportKind::Abridged | TransportKind::AbridgedObfuscated => {
                let Some(first) = self.read_decrypted(1).await? else {
                    return Ok(None);
                };
                let length = if first[0] == 0x7f {
                    let Some(rest) = self.read_decrypted(3).await? else {
                        return Ok(None);
                    };
                    usize::from(rest[0]) | usize::from(rest[1]) << 8 | usize::from(rest[2]) << 16
                } else {
                    usize::from(first[0])
                };
                self.read_decrypted(length * 4).await
            }
            TransportKind::Intermediate
            | TransportKind::IntermediateObfuscated
            | TransportKind::IntermediatePadded => {
                let Some(head) = self.read_decrypted(4).await? else {
                    return Ok(None);
                };
                let length = i32::from_le_bytes([head[0], head[1], head[2], head[3]]);
                let length = usize::try_from(length).map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidData, "negative packet length")
                })?;
                let Some(data) = self.read_decrypted(length).await? else {
                    return Ok(None);
                };
                if self.kind == TransportKind::IntermediatePadded {
                    Ok(Some(strip_padding(data)))
                } else {
                    Ok(Some(data))
                }
            }
            TransportKind::Full => {
                let Some(head) = self.read_decrypted(4).await? else {
                    return Ok(None);
                };
                let total = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
                if total < 12 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "full transport packet too small",
                    ));
                }
                let Some(rest) = self.read_decrypted(total - 4).await? else {
                    return Ok(None);
                };
                let mut packet = head;
                packet.extend_from_slice(&rest);
                let (body, checksum) = packet.split_at(packet.len() - 4);
                let expected =
                    u32::from_le_bytes([checksum[0], checksum[1], checksum[2], checksum[3]]);
                if crc32(body) != expected {
                    return Ok(None);
                }
                Ok(Some(body[8..].to_vec()))
            }
        }
    }

    async fn read_decrypted(&mut self, length: usize) -> io::Result<Option<Vec<u8>>> {
        check_packet_length(length)?;
        let mut buffer = vec![0u8; length];
        if self.fake_tls_buffer.is_some() {
            if !self.read_from_records(&mut buffer).await? {
                return Ok(None);
            }
        } else {
            let mut filled = 0;
            while filled < length {
                let read = self.stream.read(&mut buffer[filled..]).await?;
                if read == 0 {
                    return Ok(None);
                }
                filled += read;
            }
        }
        if let Some(cipher) = &mut self.decrypt {
            cipher.apply(&mut buffer);
        }
        Ok(Some(buffer))
    }
}

impl TcpTransportReceiver {
    async fn read_from_records(&mut self, out: &mut [u8]) -> io::Result<bool> {
        while self
            .fake_tls_buffer
            .as_ref()
            .expect("fake_tls present")
            .len()
            < out.len()
        {
            let Some(record) = self.read_one_record().await? else {
                return Ok(false);
            };
            self.fake_tls_buffer
                .as_mut()
                .expect("fake_tls present")
                .extend_from_slice(&record);
        }
        let buffer = self.fake_tls_buffer.as_mut().expect("fake_tls present");
        out.copy_from_slice(&buffer[..out.len()]);
        buffer.drain(..out.len());
        Ok(true)
    }

    async fn read_one_record(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut header = [0u8; 5];
        if !read_exact_or_eof(&mut self.stream, &mut header).await? {
            return Ok(None);
        }
        if header[..3] != APPLICATION_DATA_PREFIX {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "fake-TLS: expected an application-data record",
            ));
        }
        let length = usize::from(u16::from_be_bytes([header[3], header[4]]));
        let mut record = vec![0u8; length];
        if !read_exact_or_eof(&mut self.stream, &mut record).await? {
            return Ok(None);
        }
        Ok(Some(record))
    }
}

async fn read_exact_or_eof<S: AsyncReadExt + Unpin>(
    stream: &mut S,
    out: &mut [u8],
) -> io::Result<bool> {
    let mut filled = 0;
    while filled < out.len() {
        let read = stream.read(&mut out[filled..]).await?;
        if read == 0 {
            return Ok(false);
        }
        filled += read;
    }
    Ok(true)
}

async fn greet_fake_tls_proxy_with_timeout(
    stream: &mut TcpStream,
    domain: &str,
    secret: &[u8],
    timeout: Duration,
) -> io::Result<()> {
    tokio::time::timeout(timeout, greet_fake_tls_proxy(stream, domain, secret))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "fake-TLS greeting timed out"))?
}

async fn greet_fake_tls_proxy(
    stream: &mut TcpStream,
    domain: &str,
    secret: &[u8],
) -> io::Result<()> {
    let unix_time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            u32::try_from(duration.as_secs()).unwrap_or(u32::MAX)
        });
    let hello = faketls::build_client_hello(domain, secret, unix_time);
    stream.write_all(&hello.record).await?;

    // The ServerHello segment, then change-cipher-spec glued to the first
    // application record; both hashed exactly as they arrived.
    let mut response = Vec::new();
    for prefix in [
        &[0x16, 0x03, 0x03][..],
        &[0x14, 0x03, 0x03, 0x00, 0x01, 0x01, 0x17, 0x03, 0x03][..],
    ] {
        let mut head = vec![0u8; prefix.len() + 2];
        if !read_exact_or_eof(stream, &mut head).await? || &head[..prefix.len()] != prefix {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "fake-TLS: the greeting was not answered with a ServerHello",
            ));
        }
        let length = usize::from(u16::from_be_bytes([
            head[prefix.len()],
            head[prefix.len() + 1],
        ]));
        let mut body = vec![0u8; length];
        if !read_exact_or_eof(stream, &mut body).await? {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "fake-TLS: the connection closed inside the ServerHello",
            ));
        }
        response.extend_from_slice(&head);
        response.extend_from_slice(&body);
    }
    if !faketls::server_hello_is_authentic(&response, secret, &hello.random) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "fake-TLS: the proxy answered without knowing the secret",
        ));
    }
    Ok(())
}

fn frame_too_large(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, what.to_owned())
}

/// Frames one packet for `kind`. `seq_no` is only used by the full
/// transport and wraps at `u32::MAX` instead of panicking in debug
/// builds. Lengths the framing cannot represent, and abridged payloads
/// that are not a whole number of words, are errors instead of silent
/// truncation (issue #25).
fn frame_packet(kind: TransportKind, data: &[u8], seq_no: &mut u32) -> io::Result<Vec<u8>> {
    let packet = match kind {
        TransportKind::Abridged | TransportKind::AbridgedObfuscated => {
            if !data.len().is_multiple_of(4) {
                return Err(frame_too_large(
                    "abridged payload is not a whole number of words",
                ));
            }
            let length = data.len() / 4;
            if length > 0x00ff_ffff {
                return Err(frame_too_large(
                    "abridged payload exceeds the 3-byte word length",
                ));
            }
            let mut packet = Vec::with_capacity(data.len() + 4);
            if length <= 126 {
                #[allow(clippy::cast_possible_truncation)]
                packet.push(length as u8);
            } else {
                packet.push(0x7f);
                #[allow(clippy::cast_possible_truncation)]
                packet.extend_from_slice(&(length as u32).to_le_bytes()[..3]);
            }
            packet.extend_from_slice(data);
            packet
        }
        TransportKind::Intermediate | TransportKind::IntermediateObfuscated => {
            if data.len() > i32::MAX as usize {
                return Err(frame_too_large(
                    "intermediate payload exceeds the i32 length",
                ));
            }
            let mut packet = Vec::with_capacity(data.len() + 4);
            #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
            packet.extend_from_slice(&(data.len() as i32).to_le_bytes());
            packet.extend_from_slice(data);
            packet
        }
        TransportKind::IntermediatePadded => {
            if data.len() > i32::MAX as usize - 15 {
                return Err(frame_too_large("padded payload exceeds the i32 length"));
            }
            let mut pad_byte = [0u8; 1];
            getrandom::fill(&mut pad_byte).expect("OS random source");
            let padding = usize::from(pad_byte[0] & 0x0f);
            let mut packet = Vec::with_capacity(data.len() + padding + 4);
            #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
            packet.extend_from_slice(&((data.len() + padding) as i32).to_le_bytes());
            packet.extend_from_slice(data);
            let mut pad = vec![0u8; padding];
            getrandom::fill(&mut pad).expect("OS random source");
            packet.extend_from_slice(&pad);
            packet
        }
        TransportKind::Full => {
            if data.len() > u32::MAX as usize - 12 {
                return Err(frame_too_large("full payload exceeds the u32 length"));
            }
            let mut packet = Vec::with_capacity(data.len() + 12);
            #[allow(clippy::cast_possible_truncation)]
            packet.extend_from_slice(&((data.len() + 12) as u32).to_le_bytes());
            packet.extend_from_slice(&seq_no.to_le_bytes());
            *seq_no = seq_no.wrapping_add(1);
            packet.extend_from_slice(data);
            let checksum = crc32(&packet);
            packet.extend_from_slice(&checksum.to_le_bytes());
            packet
        }
    };
    Ok(packet)
}

/// Strips random padding from a padded-intermediate packet, following
/// Kurigram's `TCPIntermediatePadded.recv` rules.
fn strip_padding(mut data: Vec<u8>) -> Vec<u8> {
    let length = data.len();
    if length < 24 {
        if length >= 8 && data[..4] == [0xff, 0xff, 0xff, 0xff] {
            data.truncate(8);
        } else {
            data.truncate(4.min(length));
        }
        return data;
    }
    if data[..8] != [0u8; 8] {
        let strip = (length - 24) % 16;
        if strip > 0 {
            data.truncate(length - strip);
        }
    }
    data
}

/// Builds an obfuscated2 header: a 64-byte nonce whose last 8 bytes carry
/// the framing tag and dc id, encrypted with the stream cipher so the
/// keystream continues into the first packet. With a secret, the keys are
/// SHA-256 of nonce parts plus the secret (`MTProxy`); without one, the nonce
/// parts are the keys directly (plain obfuscated transport).
fn obfuscated2_header(
    secret: Option<&[u8]>,
    tag: [u8; 4],
    dc_id: i16,
) -> ([u8; 64], Ctr256, Ctr256) {
    let mut nonce = [0u8; 64];
    loop {
        getrandom::fill(&mut nonce).expect("OS random source");
        if nonce[0] != 0xef
            && !RESERVED_PREFIXES.contains(&nonce[..4].try_into().expect("4 bytes"))
            && nonce[4..8] != [0, 0, 0, 0]
        {
            break;
        }
    }
    let reversed_tail: Vec<u8> = nonce[8..56].iter().rev().copied().collect();

    let (encrypt_key, decrypt_key): ([u8; 32], [u8; 32]) = match secret {
        Some(secret) => (
            Sha256::digest([&nonce[8..40], secret].concat()).into(),
            Sha256::digest([&reversed_tail[..32], secret].concat()).into(),
        ),
        None => (
            nonce[8..40].try_into().expect("32 bytes"),
            reversed_tail[..32].try_into().expect("32 bytes"),
        ),
    };
    let encrypt_iv: [u8; 16] = nonce[40..56].try_into().expect("16 bytes");
    let decrypt_iv: [u8; 16] = reversed_tail[32..48].try_into().expect("16 bytes");

    let mut encrypt = Ctr256::new(&encrypt_key, &encrypt_iv);
    let decrypt = Ctr256::new(&decrypt_key, &decrypt_iv);

    nonce[56..60].copy_from_slice(&tag);
    nonce[60..62].copy_from_slice(&dc_id.to_le_bytes());
    let encrypted_tail = encrypt.process(&nonce);
    nonce[56..64].copy_from_slice(&encrypted_tail[56..64]);

    (nonce, encrypt, decrypt)
}

/// CRC-32 (IEEE), as the full transport's packet checksum.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_known_vector() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn packet_length_is_bounded_before_allocation() {
        assert!(check_packet_length(MAX_PACKET_SIZE).is_ok());
        assert!(check_packet_length(MAX_PACKET_SIZE + 1).is_err());
        assert!(check_packet_length(usize::MAX).is_err());
    }

    #[test]
    fn framing_matches_kurigram_layouts() {
        let mut seq = 0;
        // Abridged: length in words.
        assert_eq!(
            frame_packet(TransportKind::Abridged, &[1, 2, 3, 4], &mut seq).unwrap(),
            vec![1, 1, 2, 3, 4]
        );
        // Intermediate: 4-byte length.
        assert_eq!(
            frame_packet(TransportKind::Intermediate, &[1, 2, 3], &mut seq).unwrap(),
            vec![3, 0, 0, 0, 1, 2, 3]
        );
        // Full: total length, seq_no, payload, crc32.
        let packet = frame_packet(TransportKind::Full, &[9, 9], &mut seq).unwrap();
        assert_eq!(&packet[..4], &14u32.to_le_bytes());
        assert_eq!(&packet[4..8], &0u32.to_le_bytes());
        assert_eq!(seq, 1);
        let (body, checksum) = packet.split_at(packet.len() - 4);
        assert_eq!(
            crc32(body),
            u32::from_le_bytes([checksum[0], checksum[1], checksum[2], checksum[3]])
        );
        // Padded: length covers payload plus 0..=15 padding bytes.
        let packet = frame_packet(TransportKind::IntermediatePadded, &[0u8; 32], &mut seq).unwrap();
        let length = usize::try_from(i32::from_le_bytes([
            packet[0], packet[1], packet[2], packet[3],
        ]))
        .unwrap();
        assert_eq!(packet.len(), length + 4);
        assert!((32..=47).contains(&length));
    }

    #[test]
    fn frame_packet_rejects_unaligned_and_wraps_seq_no() {
        let mut seq = u32::MAX;
        assert!(frame_packet(TransportKind::Abridged, &[1, 2, 3], &mut seq).is_err());
        let packet = frame_packet(TransportKind::Full, &[9], &mut seq).unwrap();
        assert_eq!(&packet[4..8], &u32::MAX.to_le_bytes());
        assert_eq!(seq, 0);
    }

    #[tokio::test]
    async fn stalled_fake_tls_greeting_times_out() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (_socket, _) = listener.accept().await.unwrap();
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        });
        let mut stream = TcpStream::connect(address).await.unwrap();
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            greet_fake_tls_proxy_with_timeout(
                &mut stream,
                "example.com",
                &[7u8; 16],
                std::time::Duration::from_millis(100),
            ),
        )
        .await
        .expect("stalled fake-TLS greeting must not hang connect");
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
        server.abort();
    }

    #[tokio::test]
    async fn transports_roundtrip_over_a_local_socket() {
        for kind in [
            TransportKind::Abridged,
            TransportKind::Intermediate,
            TransportKind::IntermediatePadded,
            TransportKind::Full,
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                // Consume the marker, then echo raw bytes back.
                let marker_len = match kind {
                    TransportKind::Abridged => 1,
                    TransportKind::Full => 0,
                    _ => 4,
                };
                let mut marker = vec![0u8; marker_len];
                socket.read_exact(&mut marker).await.unwrap();
                let mut buffer = [0u8; 4096];
                loop {
                    let read = socket.read(&mut buffer).await.unwrap();
                    if read == 0 {
                        break;
                    }
                    socket.write_all(&buffer[..read]).await.unwrap();
                }
            });

            let mut transport = TcpTransport::connect(("127.0.0.1", address.port()), kind, None, 2)
                .await
                .unwrap();
            // A realistic MTProto-sized packet: auth_key_id(8) + msg_key(16)
            // + encrypted payload, 4-aligned, no leading zero bytes.
            // Padded framing strips (length - 24) % 16 bytes, which is the
            // padding exactly when the payload is 24 + a multiple of 16.
            let payload_len = if kind == TransportKind::IntermediatePadded {
                56
            } else {
                64
            };
            let payload: Vec<u8> = (0u8..payload_len).map(|i| i + 1).collect();
            transport.send(&payload).await.unwrap();
            let received = transport.recv().await.unwrap().unwrap();
            assert_eq!(received, payload);
            drop(transport);
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn split_sender_sends_while_receiver_is_parked() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut marker = [0u8; 1];
            socket.read_exact(&mut marker).await.unwrap();
            let mut buffer = [0u8; 5];
            socket.read_exact(&mut buffer).await.unwrap();
            buffer
        });
        let transport = TcpTransport::connect(
            ("127.0.0.1", address.port()),
            TransportKind::Abridged,
            None,
            2,
        )
        .await
        .unwrap();
        let (mut sender, mut receiver) = transport.split();
        let recv_task = tokio::spawn(async move { receiver.recv().await });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        // Regression: this send used to wait behind the parked receive
        // until the server closed the idle session.
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            sender.send(&[1, 2, 3, 4]),
        )
        .await
        .expect("send must not block behind recv")
        .unwrap();
        assert_eq!(server.await.unwrap(), [1, 1, 2, 3, 4]);
        recv_task.abort();
    }
}
