//! What Claude Code says of a user message it was given (#3218, research S-1): a
//! `command_lifecycle` line names the message by the `uuid` its line carried. `started` is the
//! receipt: from then on the message is in the agent's conversation.

use serde::Deserialize;
use uuid::Uuid;

/// One `command_lifecycle` line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Receipt {
    /// The `uuid` of the user message's line.
    pub uuid: Uuid,
    pub state: ReceiptState,
}

/// Where the message stands in the CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptState {
    /// The CLI has it and the agent does not.
    Queued,
    /// The agent has it.
    Started,
    /// The turn it was received in is over.
    Completed,
    /// The CLI dropped it.
    Cancelled,
    /// A state this build does not know: it changes nothing.
    #[serde(other)]
    Other,
}

/// The receipt `line` is, or `None` when it is another line.
pub fn parse_receipt(line: &str) -> Option<Receipt> {
    #[derive(Deserialize)]
    struct Line {
        r#type: String,
        command_uuid: Uuid,
        state: ReceiptState,
    }
    // Most lines are something else, and some are long.
    if !line.contains("command_lifecycle") {
        return None;
    }
    let line: Line = serde_json::from_str(line).ok()?;
    (line.r#type == "command_lifecycle").then_some(Receipt {
        uuid: line.command_uuid,
        state: line.state,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: Uuid = Uuid::from_u128(0x0123_4567_89ab_4def_8123_4567_89ab_cdef);

    fn line(state: &str) -> String {
        format!(
            r#"{{"type":"command_lifecycle","command_uuid":"{ID}","state":"{state}","session_id":"s","uuid":"{}"}}"#,
            Uuid::nil()
        )
    }

    #[test]
    fn a_command_lifecycle_line_is_the_receipt_of_the_message_it_names() {
        for (state, want) in [
            ("queued", ReceiptState::Queued),
            ("started", ReceiptState::Started),
            ("completed", ReceiptState::Completed),
            ("cancelled", ReceiptState::Cancelled),
            ("postponed", ReceiptState::Other),
        ] {
            assert_eq!(
                parse_receipt(&line(state)),
                Some(Receipt {
                    uuid: ID,
                    state: want
                }),
                "{state}"
            );
        }
    }

    #[test]
    fn any_other_line_is_no_receipt() {
        for other in [
            "",
            "not json command_lifecycle",
            r#"{"type":"result","result":"command_lifecycle"}"#,
            r#"{"type":"command_lifecycle","command_uuid":"no-uuid","state":"started"}"#,
            r#"{"type":"command_lifecycle","state":"started"}"#,
        ] {
            assert_eq!(parse_receipt(other), None, "{other}");
        }
    }
}
