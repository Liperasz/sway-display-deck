use std::env;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

use crate::Result;

// every sway ipc message starts with this magic string, then length and type as native-endian u32
const MAGIC: &[u8; 6] = b"i3-ipc";
const HEADER_LEN: usize = 14;

pub const RUN_COMMAND: u32 = 0;
pub const SUBSCRIBE: u32 = 2;
pub const GET_OUTPUTS: u32 = 3;

// raw connection to the socket in $SWAYSOCK (the same one swaymsg uses)
pub struct Connection {
    stream: UnixStream,
}

impl Connection {
    pub fn connect() -> Result<Self> {
        let path = env::var_os("SWAYSOCK").ok_or("SWAYSOCK is not set (is sway running?)")?;
        let stream = UnixStream::connect(&path)
            .map_err(|e| format!("cannot connect to {}: {e}", path.to_string_lossy()))?;

        Ok(Self { stream })
    }

    // sends a message and waits for the reply of the same type (events in between are skipped)
    pub fn request(&mut self, kind: u32, payload: &str) -> Result<Vec<u8>> {
        self.stream.write_all(&encode(kind, payload.as_bytes()))?;

        loop {
            let (reply_kind, body) = self.receive()?;
            if reply_kind == kind {
                return Ok(body);
            }
        }
    }

    // blocks until the next message (used by the event subscription)
    pub fn receive(&mut self) -> Result<(u32, Vec<u8>)> {
        let mut header = [0u8; HEADER_LEN];
        self.stream.read_exact(&mut header)?;
        let (kind, len) = decode_header(&header)?;

        let mut body = vec![0u8; len];
        self.stream.read_exact(&mut body)?;

        Ok((kind, body))
    }
}

fn encode(kind: u32, payload: &[u8]) -> Vec<u8> {
    let mut message = Vec::with_capacity(HEADER_LEN + payload.len());
    message.extend_from_slice(MAGIC);
    message.extend_from_slice(&(payload.len() as u32).to_ne_bytes());
    message.extend_from_slice(&kind.to_ne_bytes());
    message.extend_from_slice(payload);
    message
}

fn decode_header(header: &[u8; HEADER_LEN]) -> Result<(u32, usize)> {
    if &header[..6] != MAGIC {
        return Err("invalid reply from sway ipc".into());
    }

    let len = u32::from_ne_bytes(header[6..10].try_into()?) as usize;
    let kind = u32::from_ne_bytes(header[10..14].try_into()?);

    Ok((kind, len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_round_trip() {
        let message = encode(GET_OUTPUTS, b"abc");
        let header: [u8; HEADER_LEN] = message[..HEADER_LEN].try_into().unwrap();

        assert_eq!(decode_header(&header).unwrap(), (GET_OUTPUTS, 3));
        assert_eq!(&message[HEADER_LEN..], b"abc");
    }

    #[test]
    fn rejects_bad_magic() {
        let mut header = [0u8; HEADER_LEN];
        header[..6].copy_from_slice(b"xx-ipc");

        assert!(decode_header(&header).is_err());
    }
}
