//! Structured session mode (feature 938): the `claude` CLI over pipes, speaking stream-json.
//!
//! Render-free and process-free: [`LineSplitter`] cuts the CLI's stdout into lines, [`parse_line`]
//! turns each line into exactly one [`StructuredEvent`] (FR-014), and [`pair_tool_calls`] matches
//! tool calls with their results. The daemon owns the process and the history; the client draws.

pub mod acp;
pub mod attachment;
pub mod commands;
pub mod control;
pub mod effort;
mod event;
mod history;
pub mod input;
mod lines;
pub mod model;
mod parse;
pub mod permission;
pub mod plain;
mod receipt;
mod saved;
mod saved_queue;
mod turn;
mod user_message;

pub use event::{
    ContentBlock, ControlOutcome, Delta, NoticeKind, ReportedCommand, ReportedModel,
    SequencedEvent, StructuredEvent, Usage,
};
pub use history::{EventHistory, MAX_BYTES, MAX_EVENTS};
pub use input::{
    Message, Outgoing, QueueEntryId, QueueRefusal, QueuedMessage, QueuedSummary, Release,
    SessionInput, Submit,
};
pub use lines::LineSplitter;
pub use parse::{pair_tool_calls, parse_line};
pub use receipt::{parse_receipt, Receipt, ReceiptState};
pub use saved::{decode_events, encode_events, EVENTS_FORMAT_VERSION, MAX_EVENTS_FILE_BYTES};
pub use saved_queue::{
    decode_queue, encode_queue, SavedMessage, MAX_QUEUE_FILE_BYTES, QUEUE_FORMAT_VERSION,
};
pub use turn::{
    HandOver, HandOverEnd, InterruptAsk, InterruptOutcome, ReceiptSeen, Turn, TurnEnded, TurnId,
    TurnState,
};
pub use user_message::{encode_user_message, is_slash_command, UserMessageRefusal};
