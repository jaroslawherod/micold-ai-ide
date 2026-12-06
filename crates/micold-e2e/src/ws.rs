//! A blocking WebSocket client for the orchestrator's client API (`/api/ws`, #1732), enough for the
//! suites that speak it as the web client does (#2126 M3): the handshake with an allowed `Origin`,
//! masked text frames out, text frames in, a pong for each ping. Requests carry a client-chosen `id`;
//! [`Ws::ask`] returns the reply with that id and skips the frames that are not.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::{json, Value};

/// Any value: the server does not check the accept key's relation to it.
const KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
const MASK: [u8; 4] = [0x37, 0xfa, 0x21, 0x3d];

/// One connection.
pub struct Ws {
    stream: BufReader<TcpStream>,
    next_id: u64,
    replies: Vec<String>,
}

impl Ws {
    /// Connects to `ws://<addr>/api/ws` from `origin`, which the orchestrator must allow.
    pub fn connect(addr: SocketAddr, origin: &str) -> std::io::Result<Self> {
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(10))?;
        stream.set_read_timeout(Some(Duration::from_secs(60)))?;
        write!(
            stream,
            "GET /api/ws HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: {KEY}\r\nSec-WebSocket-Version: 13\r\nOrigin: {origin}\r\n\r\n"
        )?;
        let mut reader = BufReader::new(stream);
        let mut status = String::new();
        reader.read_line(&mut status)?;
        if status.split_whitespace().nth(1) != Some("101") {
            return Err(std::io::Error::other(format!(
                "the upgrade was refused: {}",
                status.trim()
            )));
        }
        loop {
            let mut line = String::new();
            reader.read_line(&mut line)?;
            if line.trim().is_empty() {
                break;
            }
        }
        Ok(Self {
            stream: reader,
            next_id: 1,
            replies: Vec::new(),
        })
    }

    /// Sends request `body` (an object with a `type`) and returns the reply to it.
    pub fn ask(&mut self, mut body: Value) -> std::io::Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        body["id"] = json!(id);
        self.send_text(&body.to_string())?;
        loop {
            let frame = self.read_text()?;
            let value: Value = serde_json::from_str(&frame)
                .map_err(|e| std::io::Error::other(format!("not JSON: {e}: {frame}")))?;
            if value["id"] == json!(id) {
                self.replies.push(frame);
                return Ok(value);
            }
        }
    }

    /// Sends request `body` that has no reply (`terminal_input`).
    pub fn tell(&mut self, mut body: Value) -> std::io::Result<()> {
        body["id"] = json!(self.next_id);
        self.next_id += 1;
        self.send_text(&body.to_string())
    }

    /// Every reply [`Ws::ask`] returned on this connection, as received.
    pub fn replies(&self) -> &[String] {
        &self.replies
    }

    fn send_text(&mut self, text: &str) -> std::io::Result<()> {
        self.stream
            .get_mut()
            .write_all(&encode(0x1, text.as_bytes()))
    }

    /// The next text message, answering pings on the way; an error on a close.
    fn read_text(&mut self) -> std::io::Result<String> {
        let mut message = Vec::new();
        loop {
            let (opcode, fin, payload) = read_frame(&mut self.stream)?;
            match opcode {
                0x0 | 0x1 => {
                    message.extend_from_slice(&payload);
                    if fin {
                        return String::from_utf8(message)
                            .map_err(|e| std::io::Error::other(e.to_string()));
                    }
                }
                0x8 => return Err(std::io::Error::other("the server closed the connection")),
                0x9 => self.stream.get_mut().write_all(&encode(0xA, &payload))?,
                _ => {}
            }
        }
    }
}

/// A masked, final frame (clients must mask).
fn encode(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0x80 | opcode];
    match payload.len() {
        n if n < 126 => out.push(0x80 | n as u8),
        n if n <= usize::from(u16::MAX) => {
            out.push(0x80 | 126);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            out.push(0x80 | 127);
            out.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    out.extend_from_slice(&MASK);
    out.extend(payload.iter().enumerate().map(|(i, b)| b ^ MASK[i % 4]));
    out
}

/// One frame: its opcode, whether it is final, and its unmasked payload.
fn read_frame(stream: &mut impl Read) -> std::io::Result<(u8, bool, Vec<u8>)> {
    let mut head = [0u8; 2];
    stream.read_exact(&mut head)?;
    let len = match head[1] & 0x7f {
        126 => {
            let mut b = [0u8; 2];
            stream.read_exact(&mut b)?;
            usize::from(u16::from_be_bytes(b))
        }
        127 => {
            let mut b = [0u8; 8];
            stream.read_exact(&mut b)?;
            usize::try_from(u64::from_be_bytes(b)).map_err(std::io::Error::other)?
        }
        n => usize::from(n),
    };
    let mut mask = [0u8; 4];
    let masked = head[1] & 0x80 != 0;
    if masked {
        stream.read_exact(&mut mask)?;
    }
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload)?;
    if masked {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
    }
    Ok((head[0] & 0x0f, head[0] & 0x80 != 0, payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_round_trips_short_and_long() {
        for len in [0usize, 5, 125, 126, 70_000] {
            let payload = vec![b'x'; len];
            let frame = encode(0x1, &payload);
            let (opcode, fin, back) = read_frame(&mut frame.as_slice()).unwrap();
            assert_eq!((opcode, fin, back), (0x1, true, payload), "length {len}");
        }
    }

    #[test]
    fn a_server_frame_has_no_mask() {
        let frame = [0x81, 0x02, b'h', b'i'];
        let (opcode, fin, payload) = read_frame(&mut frame.as_slice()).unwrap();
        assert_eq!(
            (opcode, fin, payload.as_slice()),
            (0x1, true, b"hi".as_slice())
        );
    }
}
