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

/// The most bytes of text one `read_session_output` reply holds (#2902): a reply stays in the
/// reader's context, and a line has no bound of its own.
pub const MAX_TAIL_BYTES: usize = 16 * 1024;

/// The last `n` of `lines` that fit in [`MAX_TAIL_BYTES`], and whether anything was left out. A
/// newest line longer than that keeps its end.
pub fn tail(mut lines: Vec<String>, n: usize) -> (Vec<String>, bool) {
    let cut = lines.len().saturating_sub(n);
    let mut bytes = 0usize;
    let mut keep_from = lines.len();
    for (i, line) in lines.iter().enumerate().skip(cut).rev() {
        bytes = bytes.saturating_add(line.len());
        if bytes > MAX_TAIL_BYTES {
            break;
        }
        keep_from = i;
    }
    if keep_from == lines.len() && n > 0 {
        if let Some(mut last) = lines.pop() {
            let start = last.ceil_char_boundary(last.len() - MAX_TAIL_BYTES);
            return (vec![last.split_off(start)], true);
        }
    }
    (lines.split_off(keep_from), keep_from > 0)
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

    #[test]
    fn tail_drops_the_oldest_lines_past_the_byte_cap() {
        let big = "x".repeat(MAX_TAIL_BYTES / 2 + 1);
        let lines = vec!["old".to_owned(), big.clone(), big.clone()];
        assert_eq!(tail(lines, 10), (vec![big], true));
    }

    #[test]
    fn a_reply_holds_at_most_16_kib_and_keeps_the_end_of_a_line_longer_than_that() {
        assert_eq!(MAX_TAIL_BYTES, 16 * 1024);
        let long = format!("{}é end", "x".repeat(MAX_TAIL_BYTES));
        let (kept, cut) = tail(vec![long], 1);
        assert!(cut);
        assert!(kept[0].len() <= MAX_TAIL_BYTES, "{}", kept[0].len());
        assert!(kept[0].ends_with("é end"));
    }
}
