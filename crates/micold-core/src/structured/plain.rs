//! A structured session's transcript as plain text lines, for an agent that reads another session
//! with `read_session_output` (#2225 D23): what a terminal tail is for a terminal session.

use super::event::{ContentBlock, SequencedEvent, StructuredEvent};

/// The transcript of `events` as plain lines, oldest first: each user message the daemon sent
/// (`UserSent`) prefixed `> `, each assistant text as it reads, each tool call as `[tool <name>]`.
/// Thinking, the CLI's own `user` lines (tool results, summaries) and everything that is not a
/// message are left out.
pub fn plain_lines(events: &[SequencedEvent]) -> Vec<String> {
    let mut lines = Vec::new();
    for event in events {
        match &event.event {
            StructuredEvent::UserSent { text, .. } => {
                lines.extend(text.lines().map(|l| format!("> {l}")));
            }
            StructuredEvent::Assistant { blocks, .. } => {
                for block in blocks {
                    match block {
                        ContentBlock::Text { text } => {
                            lines.extend(text.lines().map(str::to_owned));
                        }
                        ContentBlock::ToolUse { name, .. } => lines.push(format!("[tool {name}]")),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    lines
}

/// The last `n` of `lines`, and whether any were left out.
pub fn tail(mut lines: Vec<String>, n: usize) -> (Vec<String>, bool) {
    let cut = lines.len().saturating_sub(n);
    (lines.split_off(cut), cut > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seq(event: StructuredEvent) -> SequencedEvent {
        SequencedEvent { seq: 0, event }
    }

    #[test]
    fn messages_and_tool_calls_read_as_lines_and_the_rest_is_left_out() {
        let events = vec![
            seq(StructuredEvent::UserSent {
                text: "hi\nthere".into(),
                attachments: Vec::new(),
            }),
            seq(StructuredEvent::Assistant {
                message_id: None,
                blocks: vec![
                    ContentBlock::Thinking {
                        thinking: "hidden".into(),
                    },
                    ContentBlock::Text {
                        text: "hello".into(),
                    },
                    ContentBlock::ToolUse {
                        id: "t".into(),
                        name: "Read".into(),
                        input: "{}".into(),
                    },
                ],
                parent_tool_use_id: None,
                model: None,
                error: None,
                raw: String::new(),
            }),
            seq(StructuredEvent::User {
                blocks: vec![ContentBlock::Text {
                    text: "summary".into(),
                }],
                parent_tool_use_id: None,
                is_synthetic: true,
                raw: String::new(),
            }),
        ];
        assert_eq!(
            plain_lines(&events),
            ["> hi", "> there", "hello", "[tool Read]"]
        );
    }

    #[test]
    fn tail_keeps_the_last_lines_and_says_when_it_cut() {
        let lines: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(tail(lines.clone(), 2), (vec!["b".into(), "c".into()], true));
        assert_eq!(tail(lines.clone(), 5), (lines, false));
    }
}
