//! The MCP frames an edge link carries after `Welcome` (contracts/edge-mcp-link.md): a call id
//! unique per link matches a response to its request, never the order. serde + postcard, like
//! the link's other frames.

use serde::{Deserialize, Serialize};

use super::ServerName;

/// The largest JSON-RPC body of one frame, in bytes (4 MiB).
pub const MAX_FRAME_JSON: usize = 4 * 1024 * 1024;

/// JSON-RPC error code of "the edge is offline" (contracts/edge-mcp-link.md).
pub const EDGE_OFFLINE_CODE: i64 = -32001;

/// Why a call failed on the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrameErrorCode {
    /// The request or response body is over [`MAX_FRAME_JSON`].
    TooLarge,
    /// The link is down or absent.
    EdgeOffline,
    /// The edge's MCP server failed or did not answer in time.
    Upstream,
}

/// One frame of the MCP multiplex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum McpFrame {
    /// Orchestrator to edge: a JSON-RPC request for `server`.
    Request {
        /// Unique per link.
        call_id: u64,
        /// The MCP server on the edge.
        server: ServerName,
        /// The JSON-RPC request.
        json: String,
    },
    /// Edge to orchestrator: the JSON-RPC response of `call_id`.
    Response {
        /// The request's id.
        call_id: u64,
        /// The JSON-RPC response.
        json: String,
    },
    /// Either way: the call failed.
    Error {
        /// The failed call.
        call_id: u64,
        /// Why.
        code: FrameErrorCode,
        /// A sentence for the caller.
        message: String,
    },
    /// Orchestrator to edge: stop working on `call_id`.
    Cancel {
        /// The call to stop.
        call_id: u64,
    },
}

/// Why bytes are not a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameError(pub String);

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "bad MCP frame: {}", self.0)
    }
}

impl std::error::Error for FrameError {}

impl McpFrame {
    /// The frame's call id.
    pub fn call_id(&self) -> u64 {
        match self {
            Self::Request { call_id, .. }
            | Self::Response { call_id, .. }
            | Self::Error { call_id, .. }
            | Self::Cancel { call_id } => *call_id,
        }
    }

    /// `self`, or an `Error{TooLarge}` for the same call when its body is over the limit.
    #[must_use]
    pub fn bounded(self) -> Self {
        let json = match &self {
            Self::Request { json, .. } | Self::Response { json, .. } => json.len(),
            _ => 0,
        };
        if json <= MAX_FRAME_JSON {
            return self;
        }
        Self::Error {
            call_id: self.call_id(),
            code: FrameErrorCode::TooLarge,
            message: format!("the MCP message is {json} bytes; the limit is {MAX_FRAME_JSON}"),
        }
    }

    /// The postcard encoding of the [bounded](Self::bounded) frame.
    pub fn encode(self) -> Result<Vec<u8>, FrameError> {
        postcard::to_allocvec(&self.bounded()).map_err(|e| FrameError(e.to_string()))
    }

    /// The frame in `bytes`.
    pub fn decode(bytes: &[u8]) -> Result<Self, FrameError> {
        postcard::from_bytes(bytes).map_err(|e| FrameError(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(frame: McpFrame) {
        assert_eq!(
            McpFrame::decode(&frame.clone().encode().unwrap()).unwrap(),
            frame
        );
    }

    #[test]
    fn every_frame_kind_round_trips() {
        round_trip(McpFrame::Request {
            call_id: 7,
            server: ServerName::Grafana,
            json: r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#.into(),
        });
        round_trip(McpFrame::Response {
            call_id: 7,
            json: "{}".into(),
        });
        round_trip(McpFrame::Error {
            call_id: 7,
            code: FrameErrorCode::EdgeOffline,
            message: "edge \"acme\" is offline".into(),
        });
        round_trip(McpFrame::Cancel { call_id: 7 });
    }

    #[test]
    fn a_body_over_four_mib_becomes_a_too_large_error_of_the_same_call() {
        let big = McpFrame::Response {
            call_id: 9,
            json: "x".repeat(MAX_FRAME_JSON + 1),
        };
        let McpFrame::Error { call_id, code, .. } = big.clone().bounded() else {
            panic!("not an error");
        };
        assert_eq!((call_id, code), (9, FrameErrorCode::TooLarge));
        // The limit itself passes.
        let at = McpFrame::Response {
            call_id: 9,
            json: "x".repeat(MAX_FRAME_JSON),
        };
        assert_eq!(at.clone().bounded(), at);
        // Encoding applies the bound.
        let decoded = McpFrame::decode(&big.encode().unwrap()).unwrap();
        assert!(matches!(
            decoded,
            McpFrame::Error {
                code: FrameErrorCode::TooLarge,
                ..
            }
        ));
    }

    #[test]
    fn garbage_is_not_a_frame() {
        assert!(McpFrame::decode(&[0xff, 0xff, 0xff]).is_err());
    }
}
