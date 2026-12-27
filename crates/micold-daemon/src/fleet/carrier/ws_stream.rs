//! `WsStream<S>`: a WebSocket as a byte pipe (#1730, research R2). Each write sends one Binary
//! message; reads concatenate Binary payloads; Ping and Pong are tungstenite's. A Close (or the end
//! of the socket) reads as the end of the stream and a Text message as an error, so the link's
//! length-delimited framing, `dial::attempt`, `dial::steady` and `link::serve_connection` run on it
//! as on a Unix socket (FR-005: one link protocol).

use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::task::{ready, Context, Poll};

use bytes::{Buf, Bytes};
use futures_util::{Sink, Stream};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_tungstenite::WebSocketStream;

/// The close code of a peer told to reconnect elsewhere: "service restart" (RFC 6455 section 7.4.2,
/// the IANA registry), which the web client and the daemon link read as "redial at once".
pub const CLOSE_GOING_AWAY: u16 = 1012;

/// The WebSocket subprotocol a link upgrade names (contracts/link-carrier.md).
pub const LINK_SUBPROTOCOL: &str = "micold-link";

/// The path a link upgrade requests.
pub const LINK_PATH: &str = "/link";

/// A WebSocket read and written as bytes.
pub struct WsStream<S> {
    socket: WebSocketStream<S>,
    /// What is left of the last Binary message read.
    pending: Bytes,
    /// A Close or the socket's end was read: every later read is the end.
    ended: bool,
    /// The code and reason of the Close this side sends when it shuts the stream down.
    closing: Option<(u16, &'static str)>,
    /// What the peer's Close carried, once read (the code), for the dialing side's redial rule.
    peer_close: Arc<AtomicU32>,
    /// The Close this side queued: shutdown goes on to flush it.
    close_sent: bool,
}

/// The code of the Close the peer sent: [`NO_CLOSE_CODE`] until one arrives, and when it names no
/// code.
pub const NO_CLOSE_CODE: u32 = u32::MAX;

/// What the peer's Close carried, shared with whoever dialed: read after the stream ended.
#[derive(Clone, Debug)]
pub struct PeerClose(Arc<AtomicU32>);

impl PeerClose {
    /// The Close code the peer sent, if one was read.
    pub fn code(&self) -> Option<u16> {
        u16::try_from(self.0.load(Ordering::Acquire)).ok()
    }
}

impl<S> WsStream<S> {
    /// Wrap an upgraded `socket`.
    pub fn new(socket: WebSocketStream<S>) -> Self {
        Self {
            socket,
            pending: Bytes::new(),
            ended: false,
            closing: None,
            peer_close: Arc::new(AtomicU32::new(NO_CLOSE_CODE)),
            close_sent: false,
        }
    }

    /// When this side shuts the stream down it sends a Close with `code` and `reason` instead of
    /// a bare one: the orchestrator tells a link to redial with 1012 (#1742, FR-007).
    pub fn closing_with(mut self, code: u16, reason: &'static str) -> Self {
        self.closing = Some((code, reason));
        self
    }

    /// A handle on the code of the Close the peer sends, readable after this stream is moved.
    pub fn peer_close(&self) -> PeerClose {
        PeerClose(Arc::clone(&self.peer_close))
    }
}

fn ws_io(error: WsError) -> io::Error {
    match error {
        WsError::Io(error) => error,
        WsError::ConnectionClosed | WsError::AlreadyClosed => {
            io::Error::new(io::ErrorKind::BrokenPipe, "the WebSocket is closed")
        }
        other => io::Error::other(other),
    }
}

impl<S> AsyncRead for WsStream<S>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        while this.pending.is_empty() {
            if this.ended {
                return Poll::Ready(Ok(()));
            }
            match ready!(Pin::new(&mut this.socket).poll_next(cx)) {
                Some(Ok(Message::Binary(data))) => this.pending = data,
                Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => {}
                Some(Ok(Message::Close(frame))) => {
                    if let Some(frame) = frame {
                        this.peer_close
                            .store(u32::from(u16::from(frame.code)), Ordering::Release);
                    }
                    this.ended = true;
                }
                None => this.ended = true,
                Some(Ok(Message::Text(_))) => {
                    return Poll::Ready(Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "a link carries Binary WebSocket messages only",
                    )))
                }
                Some(Err(WsError::ConnectionClosed | WsError::AlreadyClosed)) => this.ended = true,
                Some(Err(error)) => return Poll::Ready(Err(ws_io(error))),
            }
        }
        let n = this.pending.len().min(buf.remaining());
        buf.put_slice(&this.pending[..n]);
        this.pending.advance(n);
        Poll::Ready(Ok(()))
    }
}

impl<S> AsyncWrite for WsStream<S>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        if data.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let socket = Pin::new(&mut self.socket);
        ready!(socket.poll_ready(cx)).map_err(ws_io)?;
        Pin::new(&mut self.socket)
            .start_send(Message::Binary(Bytes::copy_from_slice(data)))
            .map_err(ws_io)?;
        Poll::Ready(Ok(data.len()))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_flush(cx).map_err(ws_io)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if let (Some((code, reason)), false) = (self.closing, self.close_sent) {
            ready!(Pin::new(&mut self.socket).poll_ready(cx)).map_err(ws_io)?;
            let frame = CloseFrame {
                code: CloseCode::from(code),
                reason: reason.into(),
            };
            Pin::new(&mut self.socket)
                .start_send(Message::Close(Some(frame)))
                .map_err(ws_io)?;
            self.close_sent = true;
        }
        match ready!(Pin::new(&mut self.socket).poll_close(cx)) {
            Ok(()) | Err(WsError::ConnectionClosed | WsError::AlreadyClosed) => Poll::Ready(Ok(())),
            Err(error) => Poll::Ready(Err(ws_io(error))),
        }
    }
}

#[cfg(test)]
mod tests {
    use futures_util::SinkExt;
    use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt, DuplexStream};
    use tokio_tungstenite::tungstenite::protocol::Role;

    use super::*;

    async fn pair() -> (WebSocketStream<DuplexStream>, WebSocketStream<DuplexStream>) {
        let (a, b) = duplex(1 << 16);
        (
            WebSocketStream::from_raw_socket(a, Role::Client, None).await,
            WebSocketStream::from_raw_socket(b, Role::Server, None).await,
        )
    }

    #[tokio::test]
    async fn bytes_written_arrive_as_binary_messages_and_read_back_across_partial_reads() {
        let (client, server) = pair().await;
        let (mut writer, mut reader) = (WsStream::new(client), WsStream::new(server));
        writer.write_all(b"hello ").await.unwrap();
        writer.write_all(b"world").await.unwrap();
        writer.flush().await.unwrap();
        let mut small = [0_u8; 4];
        reader.read_exact(&mut small).await.unwrap();
        assert_eq!(&small, b"hell");
        let mut rest = [0_u8; 7];
        reader.read_exact(&mut rest).await.unwrap();
        assert_eq!(&rest, b"o world");
    }

    #[tokio::test]
    async fn a_close_reads_as_the_end_of_the_stream() {
        let (mut client, server) = pair().await;
        let mut reader = WsStream::new(server);
        client
            .send(Message::Binary(Bytes::from_static(b"ab")))
            .await
            .unwrap();
        client.close(None).await.unwrap();
        let mut all = Vec::new();
        reader.read_to_end(&mut all).await.unwrap();
        assert_eq!(all, b"ab");
        assert_eq!(reader.read(&mut [0_u8; 1]).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn a_text_message_is_an_error() {
        let (mut client, server) = pair().await;
        let mut reader = WsStream::new(server);
        client.send(Message::Text("no".into())).await.unwrap();
        let error = reader.read(&mut [0_u8; 8]).await.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[tokio::test]
    async fn shutdown_sends_a_close_the_peer_reads_as_the_end() {
        let (client, server) = pair().await;
        let (mut writer, mut reader) = (WsStream::new(client), WsStream::new(server));
        writer.write_all(b"x").await.unwrap();
        let read = tokio::spawn(async move {
            let mut all = Vec::new();
            reader.read_to_end(&mut all).await.map(|_| all)
        });
        writer.shutdown().await.unwrap();
        assert_eq!(read.await.unwrap().unwrap(), b"x");
    }
}
