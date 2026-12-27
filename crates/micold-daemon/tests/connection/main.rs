//! The daemon's `connection` integration tests, linked as one test binary (#1175): one module per former test file.
#[path = "../support/attention.rs"]
mod attention;
use attention::conn; // attention.rs loads support/conn.rs once
#[path = "../support/mod.rs"]
mod support;

mod busy_connection;
mod drive_loop;
mod framing;
mod handshake_flow;
mod link_pong_ignored;
mod logging_sink;
mod osc52_clipboard;
mod presence_counting;
mod sandbox_transport;
mod scroll_cost;
mod session_history;
mod slow_client;
mod status_relay;
mod stream_view;
mod terminal_input;
mod unread_state;
mod version_recovery;
mod vt_color_queries;
