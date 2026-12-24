// Proxy types and handshakes, mirroring Kurigram's `pyrogram.connection.proxy`
// schemes: SOCKS4, SOCKS5, HTTP CONNECT, and MTProxy (obfuscated2 and
// fake-TLS ee secrets, handled by the transport). The WEB proxy carrier is
// not implemented yet.

use std::fmt::Write as _;
use std::io;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// A proxy to connect through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proxy {
    /// SOCKS4 proxy.
    Socks4 {
        /// Proxy hostname or IP.
        hostname: String,
        /// Proxy port.
        port: u16,
        /// Optional user id.
        username: Option<String>,
    },
    /// SOCKS5 proxy.
    Socks5 {
        /// Proxy hostname or IP.
        hostname: String,
        /// Proxy port.
        port: u16,
        /// Optional username.
        username: Option<String>,
        /// Optional password.
        password: Option<String>,
    },
    /// HTTP CONNECT proxy.
    Http {
        /// Proxy hostname or IP.
        hostname: String,
        /// Proxy port.
        port: u16,
        /// Optional username.
        username: Option<String>,
        /// Optional password.
        password: Option<String>,
    },
    /// `MTProxy` with an obfuscated2 secret. A leading `0xdd` byte asks for
    /// random padding (padded intermediate framing); a bare 16-byte secret
    /// uses abridged framing.
    MtProxy {
        /// Proxy hostname or IP.
        hostname: String,
        /// Proxy port.
        port: u16,
        /// The secret bytes (16 bare, 17 with a `0xdd` marker, or `0xee`
        /// plus 16 secret bytes plus the SNI domain).
        secret: Vec<u8>,
    },
}

impl Proxy {
    /// The proxy's own address.
    #[must_use]
    pub fn address(&self) -> (&str, u16) {
        match self {
            Proxy::Socks4 { hostname, port, .. }
            | Proxy::Socks5 { hostname, port, .. }
            | Proxy::Http { hostname, port, .. }
            | Proxy::MtProxy { hostname, port, .. } => (hostname, *port),
        }
    }
}

/// Bound for one whole connect attempt: TCP connect plus the proxy or
/// fake-TLS handshake. A stalled proxy or slowloris peer must not hang
/// `connect()` (and with it auth key creation) forever (issue #25).
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

fn timed_out(what: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        format!("{what} timed out after {CONNECT_TIMEOUT:?}"),
    )
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

/// Connects to `destination` through a SOCKS4, SOCKS5, or HTTP proxy and
/// returns the tunnelled stream. `MTProxy` is handled by the transport itself.
///
/// # Errors
///
/// Returns an I/O error when the proxy connection or handshake fails.
pub async fn connect_via_proxy(proxy: &Proxy, destination: (&str, u16)) -> io::Result<TcpStream> {
    connect_via_proxy_with_timeout(proxy, destination, CONNECT_TIMEOUT).await
}

async fn connect_via_proxy_with_timeout(
    proxy: &Proxy,
    destination: (&str, u16),
    timeout: Duration,
) -> io::Result<TcpStream> {
    tokio::time::timeout(timeout, connect_via_proxy_inner(proxy, destination))
        .await
        .map_err(|_| timed_out("proxy connect"))?
}

async fn connect_via_proxy_inner(proxy: &Proxy, destination: (&str, u16)) -> io::Result<TcpStream> {
    let (host, port) = proxy.address();
    let mut stream = TcpStream::connect((host, port)).await?;
    match proxy {
        Proxy::Socks5 {
            username, password, ..
        } => {
            socks5_handshake(
                &mut stream,
                destination,
                username.as_deref(),
                password.as_deref(),
            )
            .await?;
        }
        Proxy::Socks4 { username, .. } => {
            socks4_handshake(&mut stream, destination, username.as_deref()).await?;
        }
        Proxy::Http {
            username, password, ..
        } => {
            http_handshake(
                &mut stream,
                destination,
                username.as_deref(),
                password.as_deref(),
            )
            .await?;
        }
        Proxy::MtProxy { .. } => {
            return Err(invalid(
                "MTProxy is handled by the transport, not connect_via_proxy",
            ));
        }
    }
    Ok(stream)
}

async fn socks5_handshake(
    stream: &mut TcpStream,
    destination: (&str, u16),
    username: Option<&str>,
    password: Option<&str>,
) -> io::Result<()> {
    let methods: &[u8] = if username.is_some() {
        &[0x00, 0x02]
    } else {
        &[0x00]
    };
    let mut greeting = vec![0x05, u8::try_from(methods.len()).expect("small")];
    greeting.extend_from_slice(methods);
    stream.write_all(&greeting).await?;

    let mut reply = [0u8; 2];
    stream.read_exact(&mut reply).await?;
    if reply[0] != 0x05 {
        return Err(invalid("SOCKS5 proxy replied with a bad version"));
    }
    match reply[1] {
        0x00 => {}
        0x02 => {
            let user = username.unwrap_or_default();
            let pass = password.unwrap_or_default();
            let mut auth = vec![
                0x01,
                u8::try_from(user.len()).map_err(|_| invalid("username too long"))?,
            ];
            auth.extend_from_slice(user.as_bytes());
            auth.push(u8::try_from(pass.len()).map_err(|_| invalid("password too long"))?);
            auth.extend_from_slice(pass.as_bytes());
            stream.write_all(&auth).await?;
            let mut auth_reply = [0u8; 2];
            stream.read_exact(&mut auth_reply).await?;
            if auth_reply[1] != 0x00 {
                return Err(invalid("SOCKS5 authentication failed"));
            }
        }
        _ => return Err(invalid("SOCKS5 proxy rejected all auth methods")),
    }

    let (host, port) = destination;
    let mut request = vec![0x05, 0x01, 0x00];
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        request.push(0x01);
        request.extend_from_slice(&ip.octets());
    } else if let Ok(ip) = host.parse::<std::net::Ipv6Addr>() {
        request.push(0x04);
        request.extend_from_slice(&ip.octets());
    } else {
        request.push(0x03);
        request.push(u8::try_from(host.len()).map_err(|_| invalid("hostname too long"))?);
        request.extend_from_slice(host.as_bytes());
    }
    request.extend_from_slice(&port.to_be_bytes());
    stream.write_all(&request).await?;

    let mut head = [0u8; 4];
    stream.read_exact(&mut head).await?;
    if head[0] != 0x05 || head[1] != 0x00 {
        return Err(invalid(&format!(
            "SOCKS5 connect failed with reply code {}",
            head[1]
        )));
    }
    // Skip the bound address.
    match head[3] {
        0x01 => {
            stream.read_exact(&mut [0u8; 6]).await?;
        }
        0x04 => {
            stream.read_exact(&mut [0u8; 18]).await?;
        }
        0x03 => {
            let mut len = [0u8; 1];
            stream.read_exact(&mut len).await?;
            let mut rest = vec![0u8; usize::from(len[0]) + 2];
            stream.read_exact(&mut rest).await?;
        }
        _ => return Err(invalid("SOCKS5 reply has a bad address type")),
    }
    Ok(())
}

async fn socks4_handshake(
    stream: &mut TcpStream,
    destination: (&str, u16),
    username: Option<&str>,
) -> io::Result<()> {
    let (host, port) = destination;
    let ip = if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        ip
    } else {
        let mut resolved = tokio::net::lookup_host((host, port)).await?;
        resolved
            .find_map(|addr| match addr {
                std::net::SocketAddr::V4(v4) => Some(*v4.ip()),
                std::net::SocketAddr::V6(_) => None,
            })
            .ok_or_else(|| invalid("destination has no IPv4 address for SOCKS4"))?
    };
    let mut request = vec![0x04, 0x01];
    request.extend_from_slice(&port.to_be_bytes());
    request.extend_from_slice(&ip.octets());
    if let Some(user) = username {
        request.extend_from_slice(user.as_bytes());
    }
    request.push(0x00);
    stream.write_all(&request).await?;

    let mut reply = [0u8; 8];
    stream.read_exact(&mut reply).await?;
    if reply[1] != 0x5a {
        return Err(invalid(&format!(
            "SOCKS4 connect failed with reply code {}",
            reply[1]
        )));
    }
    Ok(())
}

async fn http_handshake(
    stream: &mut TcpStream,
    destination: (&str, u16),
    username: Option<&str>,
    password: Option<&str>,
) -> io::Result<()> {
    let (host, port) = destination;
    let mut request = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n");
    if let Some(user) = username {
        let credentials = base64(format!("{user}:{}", password.unwrap_or_default()).as_bytes());
        let _ = write!(request, "Proxy-Authorization: Basic {credentials}\r\n");
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).await?;

    // Read until the end of the response headers.
    let mut response = Vec::new();
    let mut byte = [0u8; 1];
    while !response.ends_with(b"\r\n\r\n") {
        if stream.read_exact(&mut byte).await? == 0 {
            break;
        }
        response.push(byte[0]);
        if response.len() > 8192 {
            return Err(invalid("HTTP proxy response headers too large"));
        }
    }
    let text = String::from_utf8_lossy(&response);
    let status = text.split_whitespace().nth(1).unwrap_or_default();
    if status != "200" {
        return Err(invalid(&format!(
            "HTTP CONNECT failed with status {status}"
        )));
    }
    Ok(())
}

fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        out.push(TABLE[usize::from(b[0] >> 2)] as char);
        out.push(TABLE[usize::from(((b[0] & 0x03) << 4) | (b[1] >> 4))] as char);
        out.push(if chunk.len() > 1 {
            TABLE[usize::from(((b[1] & 0x0f) << 2) | (b[2] >> 6))] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[usize::from(b[2] & 0x3f)] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stalled_proxy_handshake_times_out() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (_socket, _) = listener.accept().await.unwrap();
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        });
        let proxy = Proxy::Socks5 {
            hostname: address.ip().to_string(),
            port: address.port(),
            username: None,
            password: None,
        };
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            connect_via_proxy_with_timeout(
                &proxy,
                ("127.0.0.1", 443),
                std::time::Duration::from_millis(100),
            ),
        )
        .await
        .expect("stalled proxy handshake must not hang connect");
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
        server.abort();
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"user:pass"), "dXNlcjpwYXNz");
    }
}
