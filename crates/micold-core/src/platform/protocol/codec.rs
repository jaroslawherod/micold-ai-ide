//! The shared client ↔ daemon framing codec (contracts/protocol.md §3, plan W1).
//!
//! One `tokio_util::codec` [`Encoder`]/[`Decoder`] that both binaries reuse, so the framing can
//! never drift between them. It wraps [`LengthDelimitedCodec`] (configured explicitly — `u32`
//! little-endian length, `max_frame_length = ` [`MAX_FRAME_LENGTH`], **not** the 8 MiB default) and
//! layers the 4-byte [`EnvelopeHeader`] plus the hybrid body encoding on top:
//!
//! - **Control** messages ([`ClientMsg`]/[`DaemonMsg`]) are always JSON — low volume, high debugging
//!   value, `#[serde(default)]`-evolvable.
//! - **Grid** frames ([`GridFrame`]) are `postcard`, unless `MICOLD_WIRE=json` forces JSON for a
//!   fully human-readable stream (the entire justification for the hybrid — protocol.md §3).
//!
//! The codec is role-parameterised: `In` is the control type it decodes, `Out` the control type it
//! encodes. See [`DaemonCodec`] (reads [`ClientMsg`], writes [`DaemonMsg`]) and [`ClientCodec`]
//! (the mirror). Grid frames flow in both directions.

use std::marker::PhantomData;

use bytes::{Bytes, BytesMut};
use serde::de::DeserializeOwned;
use serde::Serialize;
use tokio_util::codec::{Decoder, Encoder, LengthDelimitedCodec};

use crate::platform::protocol::envelope::{
    Encoding, EnvelopeError, EnvelopeHeader, Kind, HEADER_LEN, MAX_FRAME_LENGTH,
};
use crate::platform::protocol::grid::GridFrame;
use crate::platform::protocol::messages::{ClientMsg, DaemonMsg};
use crate::platform::protocol::routing::{RoutedEnvelope, RoutingError};

/// Which control kind a codec accepts: plain messages, or messages in a routed envelope.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Routing {
    /// [`Kind::Control`] frames only (every connection today, and every handshake).
    #[default]
    Plain,
    /// [`Kind::Routed`] frames only, once the handshake is done.
    Routed,
}

/// Whether grid frames are `postcard` (default) or JSON (`MICOLD_WIRE=json`, the debug switch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireFormat {
    /// Grid frames as `postcard` (control is always JSON regardless).
    Postcard,
    /// Grid frames as JSON too — a fully human-readable stream for debugging.
    Json,
}

impl WireFormat {
    /// Read the `MICOLD_WIRE` environment variable: `json` selects [`WireFormat::Json`], anything
    /// else (or unset) selects [`WireFormat::Postcard`].
    pub fn from_env() -> Self {
        match std::env::var("MICOLD_WIRE") {
            Ok(v) if v.eq_ignore_ascii_case("json") => WireFormat::Json,
            _ => WireFormat::Postcard,
        }
    }
}

/// A decoded inbound wire item: either a control message of type `C` or a [`GridFrame`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame<C> {
    /// A control-plane message.
    Control(C),
    /// A control message in a routed envelope.
    Routed(RoutedEnvelope<C>),
    /// A grid frame.
    Grid(GridFrame),
}

/// The length framing of every wire frame without the envelope decoded: `u32` little-endian
/// length, then the payload (its 4-byte envelope header and body). The orchestrator relays frames
/// through it, reading only the routed header (#1726).
pub fn raw_frame_codec() -> LengthDelimitedCodec {
    LengthDelimitedCodec::builder()
        .length_field_type::<u32>()
        .little_endian()
        .max_frame_length(MAX_FRAME_LENGTH)
        .new_codec()
}

/// The role-parameterised wire codec. `In` is the control type decoded from the peer; `Out` is the
/// control type encoded to the peer.
pub struct WireCodec<In, Out> {
    inner: LengthDelimitedCodec,
    format: WireFormat,
    routing: Routing,
    _in: PhantomData<fn() -> In>,
    _out: PhantomData<fn(Out)>,
}

/// The codec the **daemon** uses: it reads [`ClientMsg`], writes [`DaemonMsg`].
pub type DaemonCodec = WireCodec<ClientMsg, DaemonMsg>;

/// The codec the **client** uses: it reads [`DaemonMsg`], writes [`ClientMsg`].
pub type ClientCodec = WireCodec<DaemonMsg, ClientMsg>;

impl<In, Out> WireCodec<In, Out> {
    /// Build a codec, reading the grid-frame format from `MICOLD_WIRE`.
    pub fn new() -> Self {
        Self::with_format(WireFormat::from_env())
    }

    /// Build a codec with an explicit grid-frame format (deterministic, for tests).
    pub fn with_format(format: WireFormat) -> Self {
        let inner = LengthDelimitedCodec::builder()
            .length_field_type::<u32>()
            .little_endian()
            .max_frame_length(MAX_FRAME_LENGTH)
            .new_codec();
        Self {
            inner,
            format,
            routing: Routing::Plain,
            _in: PhantomData,
            _out: PhantomData,
        }
    }

    /// Build the codec with `routing` already selected.
    pub fn with_routing(mut self, routing: Routing) -> Self {
        self.routing = routing;
        self
    }

    /// Switch which control kind the codec accepts, e.g. after the plain handshake.
    pub fn set_routing(&mut self, routing: Routing) {
        self.routing = routing;
    }
}

impl<In, Out> Default for WireCodec<In, Out> {
    fn default() -> Self {
        Self::new()
    }
}

/// A framing / (de)serialisation failure. Every variant is a specific, loud failure.
#[derive(Debug)]
pub enum CodecError {
    /// Transport / framing error (includes a frame exceeding [`MAX_FRAME_LENGTH`], which
    /// [`LengthDelimitedCodec`] surfaces as `io::ErrorKind::InvalidData`).
    Io(std::io::Error),
    /// A malformed envelope header.
    Envelope(EnvelopeError),
    /// A frame of the wrong control kind for this codec's [`Routing`].
    WrongRouting {
        /// The routing the codec is in.
        expected: Routing,
        /// The kind that arrived.
        got: Kind,
    },
    /// A routed envelope was refused.
    Routing(RoutingError),
    /// A control frame did not arrive as JSON (protocol.md §3 requires it).
    ControlNotJson(Encoding),
    /// JSON (de)serialisation failed.
    Json(serde_json::Error),
    /// `postcard` (de)serialisation failed.
    Postcard(postcard::Error),
}

impl std::fmt::Display for CodecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CodecError::Io(e) => write!(f, "wire io error: {e}"),
            CodecError::Envelope(e) => write!(f, "envelope error: {e}"),
            CodecError::WrongRouting { expected, got } => {
                write!(f, "{got:?} frame on a codec expecting {expected:?} routing")
            }
            CodecError::Routing(e) => write!(f, "routing error: {e}"),
            CodecError::ControlNotJson(enc) => {
                write!(f, "control frame must be JSON, got encoding {enc:?}")
            }
            CodecError::Json(e) => write!(f, "json codec error: {e}"),
            CodecError::Postcard(e) => write!(f, "postcard codec error: {e}"),
        }
    }
}

impl std::error::Error for CodecError {}

impl From<CodecError> for std::io::Error {
    /// The kind survives the conversion, and that is the whole point of writing this by hand.
    ///
    /// `io::Error::other` would be shorter and is what every call site reached for first, but it
    /// reports kind `Other` — so a caller that has to tell *what went wrong* from *the other end
    /// went away* can no longer ask. `connect::vanished_mid_handshake` is exactly that caller: a
    /// client dialling at the instant an idle daemon stops sees a reset arrive through this codec,
    /// and must read it as "nobody is listening, start one" rather than as a failure to show the
    /// user (feature 028 FR-016, lifecycle contract §4.14).
    fn from(e: CodecError) -> Self {
        match e {
            CodecError::Io(io) => io,
            // The rest are genuinely this layer's own failures — a malformed envelope, a body that
            // would not deserialise — and have no kind of their own to preserve.
            other => std::io::Error::other(other),
        }
    }
}

impl From<std::io::Error> for CodecError {
    fn from(e: std::io::Error) -> Self {
        CodecError::Io(e)
    }
}
impl From<RoutingError> for CodecError {
    fn from(e: RoutingError) -> Self {
        CodecError::Routing(e)
    }
}
impl From<EnvelopeError> for CodecError {
    fn from(e: EnvelopeError) -> Self {
        CodecError::Envelope(e)
    }
}
impl From<serde_json::Error> for CodecError {
    fn from(e: serde_json::Error) -> Self {
        CodecError::Json(e)
    }
}
impl From<postcard::Error> for CodecError {
    fn from(e: postcard::Error) -> Self {
        CodecError::Postcard(e)
    }
}

impl<In, Out> WireCodec<In, Out> {
    /// Serialise a grid body honouring [`WireFormat`], returning `(encoding, bytes)`.
    fn encode_grid(&self, frame: &GridFrame) -> Result<(Encoding, Vec<u8>), CodecError> {
        match self.format {
            WireFormat::Postcard => Ok((Encoding::Postcard, postcard::to_stdvec(frame)?)),
            WireFormat::Json => Ok((Encoding::Json, serde_json::to_vec(frame)?)),
        }
    }
}

impl<In, Out> Encoder<Frame<Out>> for WireCodec<In, Out>
where
    Out: Serialize,
{
    type Error = CodecError;

    fn encode(&mut self, item: Frame<Out>, dst: &mut BytesMut) -> Result<(), Self::Error> {
        let (header, body) = match item {
            Frame::Control(msg) => (
                EnvelopeHeader::new(Encoding::Json, Kind::Control),
                serde_json::to_vec(&msg)?,
            ),
            Frame::Routed(envelope) => (
                EnvelopeHeader::new(Encoding::Json, Kind::Routed),
                serde_json::to_vec(&envelope)?,
            ),
            Frame::Grid(frame) => {
                let (encoding, body) = self.encode_grid(&frame)?;
                (EnvelopeHeader::new(encoding, Kind::Grid), body)
            }
        };

        let mut payload = BytesMut::with_capacity(HEADER_LEN + body.len());
        payload.extend_from_slice(&header.to_bytes());
        payload.extend_from_slice(&body);

        // `LengthDelimitedCodec` prepends the u32 length and enforces the cap on encode too.
        self.inner
            .encode(Bytes::from(payload), dst)
            .map_err(CodecError::Io)
    }
}

/// The [`Routing`] a control-plane `kind` belongs to.
fn wanted_routing(kind: Kind) -> Routing {
    if kind == Kind::Routed {
        Routing::Routed
    } else {
        Routing::Plain
    }
}

impl<In, Out> Decoder for WireCodec<In, Out>
where
    In: DeserializeOwned,
{
    type Item = Frame<In>;
    type Error = CodecError;

    fn decode(&mut self, src: &mut BytesMut) -> Result<Option<Self::Item>, Self::Error> {
        let Some(payload) = self.inner.decode(src)? else {
            return Ok(None);
        };
        let (header, body) = EnvelopeHeader::parse(&payload)?;
        let item = match header.kind {
            Kind::Control | Kind::Routed if self.routing != wanted_routing(header.kind) => {
                return Err(CodecError::WrongRouting {
                    expected: self.routing,
                    got: header.kind,
                });
            }
            Kind::Control => {
                // Control is JSON-only; a non-JSON control frame is a protocol violation.
                if header.encoding != Encoding::Json {
                    return Err(CodecError::ControlNotJson(header.encoding));
                }
                Frame::Control(serde_json::from_slice::<In>(body)?)
            }
            Kind::Routed => {
                if header.encoding != Encoding::Json {
                    return Err(CodecError::ControlNotJson(header.encoding));
                }
                Frame::Routed(RoutedEnvelope::<In>::from_json_slice(body)?)
            }
            Kind::Grid => {
                let frame: GridFrame = match header.encoding {
                    Encoding::Json => serde_json::from_slice(body)?,
                    Encoding::Postcard | Encoding::PostcardLz4 => postcard::from_bytes(body)?,
                };
                Frame::Grid(frame)
            }
        };
        Ok(Some(item))
    }
}
