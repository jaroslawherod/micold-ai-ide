//! A structured session's history as [`ContentEntry`] rows for `read_session` (FR-002): prose,
//! tool calls and results, and turn outcomes. Thinking, deltas and control traffic are left out;
//! nothing here carries terminal bytes (FR-006).

use super::messages::{ContentEntry, EntryKind, Role, TurnUsage};
use crate::structured::{ContentBlock, SequencedEvent, StructuredEvent, Usage};

/// The entries of `events`, numbered from 1.
pub fn entries(events: &[SequencedEvent]) -> Vec<ContentEntry> {
    let mut out: Vec<ContentEntry> = Vec::new();
    fn push(
        out: &mut Vec<ContentEntry>,
        role: Role,
        kind: EntryKind,
        (text, tool_use_id): (String, Option<String>),
        parent: Option<&String>,
    ) {
        let seq = out.len() as u64 + 1;
        out.push(ContentEntry {
            tool_use_id,
            parent_tool_use_id: parent.cloned(),
            ..ContentEntry::new(seq, role, kind, text)
        });
    }
    for sequenced in events {
        match &sequenced.event {
            StructuredEvent::UserSent { text, .. } => push(
                &mut out,
                Role::User,
                EntryKind::Text,
                (text.clone(), None),
                None,
            ),
            StructuredEvent::User {
                blocks,
                parent_tool_use_id,
                ..
            } => {
                for (kind, text) in blocks.iter().filter_map(block) {
                    // A subagent's prompt is a user message in its run: the main agent wrote it.
                    let role = match (kind, parent_tool_use_id) {
                        (EntryKind::Text, None) => Role::User,
                        (EntryKind::Text, Some(_)) => Role::Assistant,
                        _ => Role::System,
                    };
                    push(&mut out, role, kind, text, parent_tool_use_id.as_ref());
                }
            }
            StructuredEvent::Assistant {
                blocks,
                parent_tool_use_id,
                ..
            } => {
                for (kind, text) in blocks.iter().filter_map(block) {
                    push(
                        &mut out,
                        Role::Assistant,
                        kind,
                        text,
                        parent_tool_use_id.as_ref(),
                    );
                }
            }
            StructuredEvent::Result {
                subtype,
                result,
                usage,
                total_cost_usd,
                ..
            } => {
                push(
                    &mut out,
                    Role::System,
                    EntryKind::Status,
                    (result.clone().unwrap_or_else(|| subtype.clone()), None),
                    None,
                );
                if let Some(last) = out.last_mut() {
                    last.usage = turn_usage(usage.as_ref(), *total_cost_usd);
                    last.turn_end = true;
                }
            }
            StructuredEvent::Unreadable { text } => push(
                &mut out,
                Role::System,
                EntryKind::Status,
                (text.clone(), None),
                None,
            ),
            _ => {}
        }
    }
    out
}

/// A turn outcome's usage, `None` when the agent reported none. Cache reads and writes count as
/// input, as the agent bills them.
fn turn_usage(usage: Option<&Usage>, cost_usd: Option<f64>) -> Option<TurnUsage> {
    let input_tokens = usage.and_then(|u| {
        [
            u.input_tokens,
            u.cache_creation_input_tokens,
            u.cache_read_input_tokens,
        ]
        .into_iter()
        .flatten()
        .reduce(|a, b| a + b)
    });
    let output_tokens = usage.and_then(|u| u.output_tokens);
    (input_tokens.is_some() || output_tokens.is_some() || cost_usd.is_some()).then_some(TurnUsage {
        input_tokens,
        output_tokens,
        cost_usd,
    })
}

/// The entry kind, text and tool call id (a result's: the call it answers) of a content block worth
/// showing.
fn block(block: &ContentBlock) -> Option<(EntryKind, (String, Option<String>))> {
    match block {
        ContentBlock::Text { text } => Some((EntryKind::Text, (text.clone(), None))),
        ContentBlock::ToolUse { id, name, input } => Some((
            EntryKind::ToolCall,
            (format!("{name} {input}"), Some(id.clone())),
        )),
        ContentBlock::ToolResult {
            tool_use_id,
            content,
            ..
        } => Some((
            EntryKind::ToolResult,
            (content.clone(), Some(tool_use_id.clone())),
        )),
        ContentBlock::Thinking { .. } | ContentBlock::Other { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seq: u64, event: StructuredEvent) -> SequencedEvent {
        SequencedEvent { seq, event }
    }

    #[test]
    fn prose_tools_and_outcomes_become_entries_in_order() {
        let events = [
            at(
                1,
                StructuredEvent::UserSent {
                    text: "hi".into(),
                    attachments: vec![],
                },
            ),
            at(
                2,
                StructuredEvent::Assistant {
                    message_id: None,
                    blocks: vec![
                        ContentBlock::Thinking {
                            thinking: "hm".into(),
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
                },
            ),
            at(3, StructuredEvent::InterruptAsked),
            at(
                4,
                StructuredEvent::Unreadable {
                    text: "line".into(),
                },
            ),
        ];
        let got: Vec<_> = entries(&events)
            .into_iter()
            .inspect(|e| assert!(!e.turn_end, "only a turn outcome ends the turn"))
            .map(|e| (e.seq, e.role, e.kind, e.text))
            .collect();
        assert_eq!(
            got,
            [
                (1, Role::User, EntryKind::Text, "hi".to_owned()),
                (2, Role::Assistant, EntryKind::Text, "hello".to_owned()),
                (
                    3,
                    Role::Assistant,
                    EntryKind::ToolCall,
                    "Read {}".to_owned()
                ),
                (4, Role::System, EntryKind::Status, "line".to_owned()),
            ]
        );
    }

    #[test]
    fn a_tool_call_entry_names_its_tool_use_id_and_others_none() {
        let events = [at(
            1,
            StructuredEvent::Assistant {
                message_id: None,
                blocks: vec![
                    ContentBlock::Text { text: "ok".into() },
                    ContentBlock::ToolUse {
                        id: "toolu_1".into(),
                        name: "Bash".into(),
                        input: "{}".into(),
                    },
                ],
                parent_tool_use_id: None,
                model: None,
                error: None,
                raw: String::new(),
            },
        )];
        let ids: Vec<_> = entries(&events)
            .into_iter()
            .map(|e| e.tool_use_id)
            .collect();
        assert_eq!(ids, [None, Some("toolu_1".to_owned())]);
    }

    #[test]
    fn a_subagent_s_entries_name_its_run_and_a_tool_result_names_its_call() {
        let events = [
            at(
                1,
                StructuredEvent::Assistant {
                    message_id: None,
                    blocks: vec![ContentBlock::ToolUse {
                        id: "toolu_task".into(),
                        name: "Task".into(),
                        input: "{}".into(),
                    }],
                    parent_tool_use_id: None,
                    model: None,
                    error: None,
                    raw: String::new(),
                },
            ),
            at(
                2,
                StructuredEvent::Assistant {
                    message_id: None,
                    blocks: vec![ContentBlock::Text {
                        text: "looking".into(),
                    }],
                    parent_tool_use_id: Some("toolu_task".into()),
                    model: None,
                    error: None,
                    raw: String::new(),
                },
            ),
            at(
                3,
                StructuredEvent::User {
                    blocks: vec![ContentBlock::ToolResult {
                        tool_use_id: "toolu_task".into(),
                        content: "found".into(),
                        is_error: false,
                    }],
                    parent_tool_use_id: None,
                    is_synthetic: false,
                    raw: String::new(),
                },
            ),
        ];
        let got: Vec<_> = entries(&events)
            .into_iter()
            .map(|e| (e.kind, e.tool_use_id, e.parent_tool_use_id))
            .collect();
        assert_eq!(
            got,
            [
                (EntryKind::ToolCall, Some("toolu_task".to_owned()), None),
                (EntryKind::Text, None, Some("toolu_task".to_owned())),
                (EntryKind::ToolResult, Some("toolu_task".to_owned()), None),
            ]
        );
    }

    #[test]
    fn a_subagent_s_prompt_is_the_main_agent_s_words_not_the_user_s() {
        let events = [at(
            1,
            StructuredEvent::User {
                blocks: vec![ContentBlock::Text {
                    text: "List the test files.".into(),
                }],
                parent_tool_use_id: Some("toolu_task".into()),
                is_synthetic: false,
                raw: String::new(),
            },
        )];
        let entry = entries(&events).remove(0);
        assert_eq!(
            (entry.role, entry.parent_tool_use_id.as_deref()),
            (Role::Assistant, Some("toolu_task"))
        );
    }

    #[test]
    fn a_subagent_run_parsed_from_stream_json_keeps_its_tree() {
        let lines = [
            r#"{"type":"assistant","message":{"id":"m1","type":"message","role":"assistant","content":[{"type":"tool_use","id":"toolu_1","name":"Task","input":{"subagent_type":"Explore"}}]},"parent_tool_use_id":null,"session_id":"s"}"#,
            r#"{"type":"assistant","message":{"id":"m2","type":"message","role":"assistant","content":[{"type":"text","text":"Looking."}]},"parent_tool_use_id":"toolu_1","session_id":"s"}"#,
            r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"Found."}]},"parent_tool_use_id":null,"session_id":"s"}"#,
        ];
        let events: Vec<_> = lines
            .iter()
            .zip(1..)
            .map(|(line, seq)| at(seq, crate::structured::parse_line(line)))
            .collect();
        let got: Vec<_> = entries(&events)
            .into_iter()
            .map(|e| (e.tool_use_id, e.parent_tool_use_id))
            .collect();
        let task = Some("toolu_1".to_owned());
        assert_eq!(
            got,
            [(task.clone(), None), (None, task.clone()), (task, None)]
        );
    }

    #[test]
    fn a_turn_outcome_carries_its_usage_with_cache_tokens_counted_as_input() {
        let events = [at(
            1,
            StructuredEvent::Result {
                subtype: "success".into(),
                is_error: false,
                duration_ms: None,
                num_turns: None,
                total_cost_usd: Some(0.25),
                usage: Some(crate::structured::Usage {
                    input_tokens: Some(10),
                    output_tokens: Some(5),
                    cache_creation_input_tokens: Some(100),
                    cache_read_input_tokens: Some(1000),
                }),
                result: Some("done".into()),
                session_id: None,
                raw: String::new(),
            },
        )];
        let entry = entries(&events).remove(0);
        assert!(entry.turn_end, "a turn outcome ends the turn");
        let usage = entry.usage;
        assert_eq!(
            usage,
            Some(TurnUsage {
                input_tokens: Some(1110),
                output_tokens: Some(5),
                cost_usd: Some(0.25),
            })
        );
    }
}
