//! Reads the first packet of a MySQL or MariaDB server: the protocol 10 handshake. The harness reads it only to
//! learn the connection id; it never answers it, so it never logs in.

use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;

/// The largest handshake the harness accepts. Real ones are about 100 bytes.
const MAX_PACKET: usize = 1024;

/// How long the server may take to send its handshake.
const TIMEOUT: Duration = Duration::from_secs(5);

/// What the harness uses from a handshake.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Handshake {
    /// The server's version text.
    pub(crate) server_version: String,
    /// The id of the connection on the server, as `information_schema.PROCESSLIST` shows it.
    pub(crate) connection_id: u32,
}

/// Reads one packet from the stream and parses it as a handshake.
pub(crate) async fn read(stream: &mut TcpStream) -> Result<Handshake, String> {
    let packet = tokio::time::timeout(TIMEOUT, read_packet(stream))
        .await
        .map_err(|_| format!("no handshake within {} s", TIMEOUT.as_secs()))??;
    parse(&packet)
}

async fn read_packet(stream: &mut TcpStream) -> Result<Vec<u8>, String> {
    let mut header = [0_u8; 4];
    stream
        .read_exact(&mut header)
        .await
        .map_err(|error| format!("reading the packet header: {error}"))?;
    let length =
        usize::from(header[0]) | usize::from(header[1]) << 8 | usize::from(header[2]) << 16;
    if length > MAX_PACKET {
        return Err(format!(
            "a packet of {length} bytes is too long for a handshake"
        ));
    }
    let mut payload = vec![0_u8; length];
    stream
        .read_exact(&mut payload)
        .await
        .map_err(|error| format!("reading the packet: {error}"))?;
    Ok(payload)
}

/// Parses the payload of a handshake packet (the packet without its 4-byte header).
pub(crate) fn parse(payload: &[u8]) -> Result<Handshake, String> {
    match payload.first() {
        Some(10) => {}
        Some(0xff) => {
            let code = payload
                .get(1..3)
                .map_or(0, |bytes| u16::from_le_bytes([bytes[0], bytes[1]]));
            let message = String::from_utf8_lossy(payload.get(3..).unwrap_or_default());
            return Err(format!("the server sent error {code}: {message}"));
        }
        Some(other) => return Err(format!("protocol version {other}, expected 10")),
        None => return Err("an empty packet".to_owned()),
    }
    let rest = &payload[1..];
    let end = rest
        .iter()
        .position(|&byte| byte == 0)
        .ok_or("the server version has no terminating zero byte")?;
    let server_version = std::str::from_utf8(&rest[..end])
        .map_err(|_| "the server version is not UTF-8")?
        .to_owned();
    let id_bytes: [u8; 4] = rest
        .get(end + 1..end + 5)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or("the packet ends before the connection id")?;
    Ok(Handshake {
        server_version,
        connection_id: u32::from_le_bytes(id_bytes),
    })
}
