//! A structured session's history as [`ContentEntry`] rows for `read_session` (FR-002): prose,
//! tool calls and results, and turn outcomes. Thinking and the CLI's other lines are left out
//! unless `raw` asks for them (#2061 T266); deltas never; nothing here carries terminal bytes
//! (FR-006).

use std::collections::{HashMap, HashSet};

use super::messages::{ContentEntry, EarlierEntries, EntryKind, Role, TurnUsage};
use crate::sessions::structured::{ContentBlock, SequencedEvent, StructuredEvent, Usage};

/// The `error` of an assistant message Claude Code writes when it is not signed in (#943 R9).
const AUTH_FAILED: &str = "authentication_failed";

/// The CLI's own words for a turn the user stopped, as the user message it writes; the second while
/// a tool ran (#941 P-4).
const INTERRUPTED: [&str; 2] = [
    "[Request interrupted by user]",
    "[Request interrupted by user for tool use]",
];

/// Reads a history batch by batch: a turn outcome alone does not say that a stop made it, an
/// earlier event does (#3001 FR-004).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Transcriber {
    /// A stop was asked for the turn in progress.
    stop_asked: bool,
}

impl Transcriber {
    /// The entries of `events`, numbered from 1. With `raw`, also the ones the transcript leaves out
    /// by default: thinking, and the CLI's other lines, as written (#2061 T266). Status changes and
    /// control answers are never shown: an `initialize` answer carries the signed-in
    /// account.
    pub fn entries(&mut self, events: &[SequencedEvent], raw: bool) -> Vec<ContentEntry> {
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
                // The daemon's note of a stop: kept with the history, so a reload shows the same.
                StructuredEvent::InterruptAsked => self.stop_asked = true,
                StructuredEvent::User {
                    blocks,
                    parent_tool_use_id: None,
                    ..
                } if says_interrupted(blocks) => self.stop_asked = true,
                StructuredEvent::UserSent { text, attachments } => {
                    // A stop that was asked stays until the turn's end: a message sent now can be
                    // received in the turn that ends interrupted (#3218).
                    push(
                        &mut out,
                        Role::User,
                        EntryKind::Text,
                        (text.clone(), None),
                        None,
                    );
                    if let Some(sent) = out.last_mut() {
                        sent.attachments = attachments.clone();
                    }
                }
                StructuredEvent::User {
                    blocks,
                    parent_tool_use_id,
                    raw: line,
                    ..
                } => {
                    for b in blocks {
                        let Some((kind, text)) = block(b, raw) else {
                            continue;
                        };
                        let role = if kind == EntryKind::Text {
                            Role::User
                        } else {
                            Role::System
                        };
                        push(&mut out, role, kind, text, parent_tool_use_id.as_ref());
                        // A refused call: the client ends its run as failed (#2232 FR-002).
                        if let (ContentBlock::ToolResult { is_error: true, .. }, Some(last)) =
                            (b, out.last_mut())
                        {
                            last.is_error = true;
                        }
                    }
                    if raw && blocks.is_empty() {
                        push(
                            &mut out,
                            Role::System,
                            EntryKind::Raw,
                            (line.clone(), None),
                            parent_tool_use_id.as_ref(),
                        );
                    }
                }
                StructuredEvent::Assistant {
                    blocks,
                    parent_tool_use_id,
                    error,
                    raw: line,
                    ..
                } => {
                    let before = out.len();
                    for (kind, text) in blocks.iter().filter_map(|b| block(b, raw)) {
                        push(
                            &mut out,
                            Role::Assistant,
                            kind,
                            text,
                            parent_tool_use_id.as_ref(),
                        );
                    }
                    if error.as_deref() == Some(AUTH_FAILED) {
                        for entry in &mut out[before..] {
                            entry.sign_in_needed = true;
                        }
                    }
                    // A message without blocks, or with an `error` and nothing else shown, is its line.
                    if raw && (blocks.is_empty() || (error.is_some() && out.len() == before)) {
                        push(
                            &mut out,
                            Role::Assistant,
                            EntryKind::Raw,
                            (line.clone(), None),
                            parent_tool_use_id.as_ref(),
                        );
                    }
                }
                StructuredEvent::Result {
                    subtype,
                    is_error,
                    result,
                    usage,
                    total_cost_usd,
                    ..
                } => {
                    // A success was answered, whatever was asked meanwhile.
                    let interrupted = std::mem::take(&mut self.stop_asked) && *is_error;
                    let text = if interrupted {
                        String::new()
                    } else {
                        result.clone().unwrap_or_else(|| subtype.clone())
                    };
                    push(
                        &mut out,
                        Role::System,
                        EntryKind::Status,
                        (text, None),
                        None,
                    );
                    if let Some(last) = out.last_mut() {
                        last.interrupted = interrupted;
                        last.usage = turn_usage(usage.as_ref(), *total_cost_usd);
                        last.turn_end = true;
                    }
                }
                // The CLI exited mid-turn: a turn outcome with no text of its own; the client says so in
                // its language, and ends every subagent run, a background one too (#2198 FR-010).
                StructuredEvent::TurnEndedWithoutResult => {
                    push(
                        &mut out,
                        Role::System,
                        EntryKind::Status,
                        (String::new(), None),
                        None,
                    );
                    if let Some(last) = out.last_mut() {
                        last.turn_end = true;
                        last.cli_exited = true;
                        last.interrupted = std::mem::take(&mut self.stop_asked);
                    }
                }
                // #1737 M2: the model answering from here on, and Claude Code's reason for keeping
                // the one it had.
                StructuredEvent::ModelChanged { model } => push(
                    &mut out,
                    Role::System,
                    EntryKind::ModelChanged,
                    (model.clone(), None),
                    None,
                ),
                StructuredEvent::ModelRefused { model, message } => {
                    push(
                        &mut out,
                        Role::System,
                        EntryKind::ModelRefused,
                        (message.clone(), None),
                        None,
                    );
                    if let Some(last) = out.last_mut() {
                        last.model = Some(model.clone());
                    }
                }
                StructuredEvent::Unreadable { text } => push(
                    &mut out,
                    Role::System,
                    EntryKind::Status,
                    (text.clone(), None),
                    None,
                ),
                // Not `Status` or `ControlResponse`: the
                // `initialize` answer carries the signed-in account (email, organization). An answer
                // that failed to parse stays out too.
                StructuredEvent::Unrecognised { raw: line } if is_control_response(line) => {}
                // A background task's end (`task_notification`): a second result for its agent call,
                // so the client ends the background run (#2198 FR-010).
                StructuredEvent::Unrecognised { raw: line } if task_ended(line).is_some() => {
                    let (id, summary) = task_ended(line).unwrap_or_default();
                    push(
                        &mut out,
                        Role::System,
                        EntryKind::ToolResult,
                        (summary, Some(id)),
                        None,
                    );
                }
                StructuredEvent::Init { raw: line, .. }
                | StructuredEvent::CompactBoundary { raw: line, .. }
                | StructuredEvent::ConversationReset { raw: line, .. }
                | StructuredEvent::Unrecognised { raw: line }
                    if raw =>
                {
                    push(
                        &mut out,
                        Role::System,
                        EntryKind::Raw,
                        (line.clone(), None),
                        None,
                    )
                }
                // #2740: what the agent or daemon says outside the conversation (sign-in needed, a
                // resume that failed, a declined permission). Never a turn end.
                StructuredEvent::Notice { text, .. } => push(
                    &mut out,
                    Role::System,
                    EntryKind::Status,
                    (text.clone(), None),
                    None,
                ),
                // Shown nowhere on purpose; listed so a new variant fails to compile here.
                StructuredEvent::Init { .. }
                | StructuredEvent::CompactBoundary { .. }
                | StructuredEvent::ConversationReset { .. }
                | StructuredEvent::Unrecognised { .. }
                | StructuredEvent::StreamDelta { .. }
                | StructuredEvent::Status { .. }
                | StructuredEvent::ControlResponse { .. }
                | StructuredEvent::OversizedOnWire { .. }
                | StructuredEvent::CommandsReported { .. }
                | StructuredEvent::KindSwitched { .. }
                | StructuredEvent::EffortChanged { .. }
                | StructuredEvent::EffortRefused { .. } => {}
            }
        }
        out
    }
}

/// Whether a user message is the CLI's own note that the turn was stopped.
fn says_interrupted(blocks: &[ContentBlock]) -> bool {
    matches!(blocks, [ContentBlock::Text { text }] if INTERRUPTED.contains(&text.as_str()))
}

/// The agent call id and summary of a `{"type":"system","subtype":"task_notification"}` line that
/// names its call.
fn task_ended(line: &str) -> Option<(String, String)> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    if v["type"] != "system" || v["subtype"] != "task_notification" {
        return None;
    }
    let id = v["tool_use_id"].as_str().filter(|s| !s.is_empty())?;
    let summary = v["summary"].as_str().unwrap_or_default();
    Some((id.to_owned(), summary.to_owned()))
}

/// Whether a CLI line's top-level `type` is `control_response`.
fn is_control_response(line: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line)
        .is_ok_and(|v| v.get("type").and_then(|t| t.as_str()) == Some("control_response"))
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

/// The entry kind, text and tool call id (a result's: the call it answers) of a content block
/// worth showing; thinking and unknown blocks only with `raw`.
fn block(block: &ContentBlock, raw: bool) -> Option<(EntryKind, (String, Option<String>))> {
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
        // Empty thinking (a signature only) has nothing to show.
        ContentBlock::Thinking { thinking } if raw && !thinking.is_empty() => {
            Some((EntryKind::Thinking, (thinking.clone(), None)))
        }
        ContentBlock::Other { raw: line } if raw => Some((EntryKind::Raw, (line.clone(), None))),
        ContentBlock::Thinking { .. } | ContentBlock::Other { .. } => None,
    }
}

/// Which entries `open_transcript` asks for (#3522): see [`window`].
#[derive(Debug, Clone, Copy, Default)]
pub struct TranscriptWindow {
    /// Only the newest main-agent entries; all when absent.
    pub tail: Option<u32>,
    /// With `tail`, also every entry from this `seq` on.
    pub from: Option<u64>,
}

/// The newest `tail` main-agent entries of `entries`, and everything from `from` on, with what
/// was left out (#3522). `tail` absent: all of them. The cut moves back so that no subagent entry
/// is kept without the call that started it, and no tool result without its call.
pub fn window(
    mut entries: Vec<ContentEntry>,
    tail: Option<u32>,
    from: Option<u64>,
) -> (Vec<ContentEntry>, Option<EarlierEntries>) {
    let Some(tail) = tail else {
        return (entries, None);
    };
    let main = |e: &ContentEntry| e.parent_tool_use_id.is_none();
    let mut start = entries
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, e)| main(e))
        .nth((tail.max(1) - 1) as usize)
        .map_or(0, |(i, _)| i);
    if let Some(from) = from {
        start = start.min(entries.partition_point(|e| e.seq < from));
    }
    let mut calls: HashMap<&str, usize> = HashMap::new();
    for (i, e) in entries.iter().enumerate() {
        if let (EntryKind::ToolCall, Some(id)) = (e.kind, &e.tool_use_id) {
            calls.entry(id).or_insert(i);
        }
    }
    let mut i = entries.len();
    while i > start {
        i -= 1;
        let e = &entries[i];
        let result = (e.kind == EntryKind::ToolResult).then_some(e.tool_use_id.as_ref());
        for id in [e.parent_tool_use_id.as_ref(), result.flatten()]
            .into_iter()
            .flatten()
        {
            if let Some(&call) = calls.get(id.as_str()) {
                start = start.min(call);
            }
        }
    }
    if start == 0 {
        return (entries, None);
    }
    let kept = entries.split_off(start);
    (kept, Some(summary(entries)))
}

/// What `left_out` holds that a view of the entries after it still shows or uses.
fn summary(left_out: Vec<ContentEntry>) -> EarlierEntries {
    let mut out = EarlierEntries::default();
    let mut calls = HashSet::new();
    let mut usage: Option<TurnUsage> = None;
    for e in left_out {
        if e.parent_tool_use_id.is_none() {
            out.entries += 1;
        }
        if let (EntryKind::ToolCall, Some(id)) = (e.kind, &e.tool_use_id) {
            let name = e.text.split(' ').next();
            if calls.insert(id.clone()) && matches!(name, Some("Task" | "Agent")) {
                out.subagents += 1;
            }
        }
        if let Some(turn) = &e.usage {
            let sum = usage.get_or_insert(TurnUsage {
                input_tokens: Some(0),
                output_tokens: Some(0),
                cost_usd: None,
            });
            sum.input_tokens = Some(sum.input_tokens.unwrap_or(0) + turn.input_tokens.unwrap_or(0));
            sum.output_tokens =
                Some(sum.output_tokens.unwrap_or(0) + turn.output_tokens.unwrap_or(0));
            sum.cost_usd = turn.cost_usd.or(sum.cost_usd);
        }
        if e.role == Role::User && e.kind == EntryKind::Text && e.parent_tool_use_id.is_none() {
            out.sent.push(e);
        }
    }
    out.tool_calls = calls.len() as u64;
    out.usage = usage;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(events: &[SequencedEvent], raw: bool) -> Vec<ContentEntry> {
        Transcriber::default().entries(events, raw)
    }

    fn at(seq: u64, event: StructuredEvent) -> SequencedEvent {
        SequencedEvent { seq, event }
    }

    fn entry(seq: u64, role: Role, kind: EntryKind, text: &str) -> ContentEntry {
        ContentEntry::new(seq, role, kind, text.to_owned())
    }

    fn tool(mut e: ContentEntry, id: &str, parent: Option<&str>) -> ContentEntry {
        e.tool_use_id = Some(id.to_owned());
        e.parent_tool_use_id = parent.map(str::to_owned);
        e
    }

    fn seqs_of(entries: &[ContentEntry]) -> Vec<u64> {
        entries.iter().map(|e| e.seq).collect()
    }

    /// #3522: a question, a subagent with one call of its own, its result, and an answer.
    fn long() -> Vec<ContentEntry> {
        let mut done = entry(6, Role::System, EntryKind::Status, "Done.");
        done.usage = Some(TurnUsage {
            input_tokens: Some(3),
            output_tokens: Some(2),
            cost_usd: Some(0.5),
        });
        let call = |seq, text| entry(seq, Role::Assistant, EntryKind::ToolCall, text);
        let result = |seq| entry(seq, Role::System, EntryKind::ToolResult, "ok");
        vec![
            entry(1, Role::User, EntryKind::Text, "go"),
            tool(call(2, "Task {}"), "t1", None),
            tool(call(3, "Bash {}"), "b1", Some("t1")),
            tool(result(4), "b1", Some("t1")),
            tool(result(5), "t1", None),
            done,
            entry(7, Role::Assistant, EntryKind::Text, "answer"),
        ]
    }

    #[test]
    fn without_a_tail_the_window_is_everything() {
        let (kept, earlier) = window(long(), None, None);
        assert_eq!((kept.len(), earlier), (7, None));
        let (kept, earlier) = window(long(), Some(100), None);
        assert_eq!((kept.len(), earlier), (7, None));
    }

    #[test]
    fn the_window_says_what_it_left_out() {
        let (kept, earlier) = window(long(), Some(2), None);
        assert_eq!(seqs_of(&kept), [6, 7]);
        let earlier = earlier.expect("entries were left out");
        assert_eq!(
            (earlier.entries, earlier.tool_calls, earlier.subagents),
            (3, 2, 1)
        );
        assert_eq!(earlier.usage, None);
        assert_eq!(seqs_of(&earlier.sent), [1]);
        let (_, earlier) = window(long(), Some(1), None);
        let usage = earlier.expect("left out").usage.expect("a turn's usage");
        assert_eq!(
            (usage.input_tokens, usage.output_tokens, usage.cost_usd),
            (Some(3), Some(2), Some(0.5))
        );
    }

    #[test]
    fn the_cut_keeps_a_result_with_its_call_and_its_subagent() {
        // The third newest main entry is the subagent's result: its call comes along.
        let (kept, _) = window(long(), Some(3), None);
        assert_eq!(seqs_of(&kept), [2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn from_widens_the_window() {
        let (kept, _) = window(long(), Some(1), Some(6));
        assert_eq!(seqs_of(&kept), [6, 7]);
        let (kept, _) = window(long(), Some(1), Some(4));
        assert_eq!(seqs_of(&kept), [2, 3, 4, 5, 6, 7]);
    }

    /// #2740: every kind of notice is a system status entry that does not end the turn.
    #[test]
    fn a_notice_is_a_status_entry_not_a_turn_end() {
        for (i, kind) in ["Info", "AuthRequired", "Steered"].into_iter().enumerate() {
            let text = format!("Sign-in needed {i}");
            let got = entries(
                &[at(
                    1,
                    // Built from its wire form: platform code names no domain type here.
                    serde_json::from_value(serde_json::json!({
                        "Notice": {"kind": kind, "text": text}
                    }))
                    .expect("a notice"),
                )],
                false,
            );
            assert_eq!(got.len(), 1, "{kind:?}");
            assert_eq!(got[0].role, Role::System);
            assert_eq!(got[0].kind, EntryKind::Status);
            assert_eq!(got[0].text, text);
            assert!(!got[0].turn_end && !got[0].interrupted, "{kind:?}");
        }
    }

    /// #1737 M2: an accepted model change and a refused one are system entries.
    #[test]
    fn model_notes_become_model_entries() {
        let events = [
            at(
                1,
                StructuredEvent::ModelChanged {
                    model: "claude-opus-4-7".into(),
                },
            ),
            at(
                2,
                StructuredEvent::ModelRefused {
                    model: "gpt-9".into(),
                    message: "Model 'gpt-9' not found".into(),
                },
            ),
        ];
        let entries = entries(&events, false);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].kind, EntryKind::ModelChanged);
        assert_eq!(entries[0].role, Role::System);
        assert_eq!(entries[0].text, "claude-opus-4-7");
        assert_eq!(entries[0].model, None);
        assert_eq!(entries[1].kind, EntryKind::ModelRefused);
        assert_eq!(entries[1].text, "Model 'gpt-9' not found");
        assert_eq!(entries[1].model.as_deref(), Some("gpt-9"));
        let json = serde_json::to_value(&entries[1]).unwrap();
        assert_eq!(json["kind"], "model_refused");
        assert_eq!(json["model"], "gpt-9");
    }

    #[test]
    fn a_sent_message_names_its_pictures_and_one_without_names_nothing() {
        let sent = |seq, attachments: Vec<String>| {
            let text = "look".into();
            at(seq, StructuredEvent::UserSent { text, attachments })
        };
        let names = vec!["a.png".to_string(), "b.jpg".to_string()];
        let entries = entries(&[sent(1, names.clone()), sent(2, Vec::new())], false);
        assert_eq!(entries[0].attachments, names);
        let bare = serde_json::to_value(&entries[1]).unwrap();
        assert_eq!(bare.get("attachments"), None);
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
        let got: Vec<_> = entries(&events, false)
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
        let ids: Vec<_> = entries(&events, false)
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
        let got: Vec<_> = entries(&events, false)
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
    fn a_tool_results_error_marks_its_entry_and_a_task_end_does_not() {
        let result = |id: &str, is_error| StructuredEvent::User {
            blocks: vec![ContentBlock::ToolResult {
                tool_use_id: id.into(),
                content: "x".into(),
                is_error,
            }],
            parent_tool_use_id: None,
            is_synthetic: false,
            raw: String::new(),
        };
        let ended = StructuredEvent::Unrecognised {
            raw: r#"{"type":"system","subtype":"task_notification","tool_use_id":"t3","summary":"done"}"#
                .into(),
        };
        let out = entries(
            &[
                at(1, result("t1", true)),
                at(2, result("t2", false)),
                at(3, ended),
            ],
            false,
        );
        let got: Vec<_> = out.iter().map(|e| (e.kind, e.is_error)).collect();
        assert_eq!(
            got,
            [
                (EntryKind::ToolResult, true),
                (EntryKind::ToolResult, false),
                (EntryKind::ToolResult, false),
            ]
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
            .map(|(line, seq)| at(seq, crate::sessions::structured::parse_line(line)))
            .collect();
        let got: Vec<_> = entries(&events, false)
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
    fn with_raw_a_subagent_s_thinking_and_unknown_blocks_stay_under_its_run() {
        let events = [at(
            1,
            StructuredEvent::Assistant {
                message_id: None,
                blocks: vec![
                    ContentBlock::Thinking {
                        thinking: "hm".into(),
                    },
                    ContentBlock::Other { raw: "{}".into() },
                ],
                parent_tool_use_id: Some("toolu_task".into()),
                model: None,
                error: None,
                raw: String::new(),
            },
        )];
        let got: Vec<_> = entries(&events, true)
            .into_iter()
            .map(|e| (e.kind, e.parent_tool_use_id))
            .collect();
        let task = Some("toolu_task".to_owned());
        assert_eq!(
            got,
            [(EntryKind::Thinking, task.clone()), (EntryKind::Raw, task)]
        );
    }

    /// #2740 M1c L2: an ACP agent's cancelled turn is an error result, so with Stop asked the
    /// transcript shows the turn interrupted, not the text "cancelled".
    #[test]
    fn an_acp_cancel_after_a_stop_shows_the_turn_interrupted() {
        let result = |is_error| StructuredEvent::Result {
            subtype: "cancelled".into(),
            is_error,
            duration_ms: None,
            num_turns: None,
            total_cost_usd: None,
            usage: None,
            result: None,
            session_id: None,
            raw: String::new(),
        };
        let events = [at(1, StructuredEvent::InterruptAsked), at(2, result(true))];
        let entry = entries(&events, false).remove(0);
        assert!(entry.interrupted && entry.turn_end);
        assert_eq!(entry.text, "");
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
                usage: Some(crate::sessions::structured::Usage {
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
        let entry = entries(&events, false).remove(0);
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

    /// #2198 FR-010: a CLI that exited mid-turn is a turn outcome marked `cli_exited`, absent from
    /// any other entry on the wire.
    #[test]
    fn an_exit_mid_turn_is_a_cli_exited_turn_outcome() {
        let out = entries(&[at(1, StructuredEvent::TurnEndedWithoutResult)], false);
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(out[0].kind, EntryKind::Status);
        assert!(out[0].turn_end && out[0].cli_exited, "{:?}", out[0]);
        let wire = serde_json::to_value(ContentEntry::new(
            1,
            Role::System,
            EntryKind::Status,
            "x".into(),
        ))
        .unwrap();
        assert!(
            wire.get("cli_exited").is_none(),
            "absent when false: {wire}"
        );
    }

    /// #2198 FR-010: the recorded background-subagent stream: its `task_notification` is a second
    /// result for the agent call, after the launch answer.
    #[test]
    fn a_background_tasks_notification_is_a_second_result_for_its_call() {
        let fixture = include_str!("../../../tests/fixtures/stream-json/background-subagent.jsonl");
        let events: Vec<SequencedEvent> = fixture
            .lines()
            .enumerate()
            .map(|(i, l)| at(i as u64 + 1, crate::sessions::structured::parse_line(l)))
            .collect();
        let out = entries(&events, false);
        let id = "toolu_012YB28eQi4RFYSnc6APduis";
        let results: Vec<_> = out
            .iter()
            .filter(|e| e.kind == EntryKind::ToolResult && e.tool_use_id.as_deref() == Some(id))
            .collect();
        assert_eq!(results.len(), 2, "{results:?}");
        assert!(
            results[1].text.contains("The number is 42"),
            "{:?}",
            results[1]
        );
    }

    /// #2205: what Claude Code 2.1.337, not signed in, answers a structured session's first prompt
    /// (captured from the real CLI): its entry asks the client to say how to sign in; an ordinary
    /// answer does not.
    #[test]
    fn a_signed_out_claude_answer_is_marked_sign_in_needed() {
        let line = r#"{"type":"assistant","message":{"id":"8a2b2614-dbcf-4f01-9f0c-29bc6d7966f1","model":"<synthetic>","role":"assistant","stop_reason":"stop_sequence","type":"message","content":[{"type":"text","text":"Not logged in · Please run /login"}]},"parent_tool_use_id":null,"session_id":"6962c86d-bbdd-4b51-a61f-161d4bfbf435","uuid":"0492a0e1-3c8d-40fc-8cad-4320f01c103a","error":"authentication_failed","is_api_error_message":true,"api_error":"no_credential"}"#;
        let events = [
            at(1, crate::sessions::structured::parse_line(line)),
            at(
                2,
                assistant(
                    vec![ContentBlock::Text {
                        text: "fine".into(),
                    }],
                    "",
                ),
            ),
        ];
        let out = entries(&events, false);
        assert_eq!(out.len(), 2, "{out:?}");
        assert_eq!(out[0].text, "Not logged in · Please run /login");
        assert!(out[0].sign_in_needed, "{:?}", out[0]);
        assert!(!out[1].sign_in_needed, "{:?}", out[1]);
        let wire = serde_json::to_value(&out[1]).unwrap();
        assert!(
            wire.get("sign_in_needed").is_none(),
            "absent when false: {wire}"
        );
    }

    fn assistant(blocks: Vec<ContentBlock>, raw: &str) -> StructuredEvent {
        StructuredEvent::Assistant {
            message_id: None,
            blocks,
            parent_tool_use_id: None,
            model: None,
            error: None,
            raw: raw.into(),
        }
    }

    /// The events `entries` leaves out by default, and one it shows.
    fn quiet_events() -> Vec<SequencedEvent> {
        vec![
            at(
                1,
                StructuredEvent::Init {
                    session_id: "s".into(),
                    model: None,
                    cwd: None,
                    tools: vec![],
                    permission_mode: None,
                    slash_commands: vec![],
                    skills: vec![],
                    terminal_slash_commands: vec![],
                    raw: "INIT".into(),
                },
            ),
            at(
                2,
                assistant(
                    vec![
                        ContentBlock::Thinking {
                            thinking: "hm".into(),
                        },
                        ContentBlock::Other {
                            raw: "BLOCK".into(),
                        },
                        ContentBlock::Text { text: "ok".into() },
                    ],
                    "ASSISTANT",
                ),
            ),
            at(
                3,
                StructuredEvent::Status {
                    permission_mode: None,
                    raw: "STATUS".into(),
                },
            ),
            at(
                4,
                StructuredEvent::StreamDelta {
                    event_type: "content_block_delta".into(),
                    index: None,
                    delta: None,
                    parent_tool_use_id: None,
                    raw: "DELTA".into(),
                },
            ),
            at(
                5,
                StructuredEvent::Unrecognised {
                    raw: "UNKNOWN".into(),
                },
            ),
            at(
                6,
                StructuredEvent::CompactBoundary {
                    trigger: None,
                    pre_tokens: None,
                    post_tokens: None,
                    raw: "COMPACT".into(),
                },
            ),
            at(
                7,
                StructuredEvent::ConversationReset {
                    trigger: None,
                    raw: "RESET".into(),
                },
            ),
            at(
                8,
                StructuredEvent::ControlResponse {
                    request_id: "r".into(),
                    outcome: crate::sessions::structured::ControlOutcome::Success("null".into()),
                    raw: "CONTROL".into(),
                },
            ),
            at(9, StructuredEvent::InterruptAsked),
            at(
                10,
                assistant(
                    vec![ContentBlock::Thinking {
                        thinking: String::new(),
                    }],
                    "SIGNATURE ONLY",
                ),
            ),
            at(11, assistant(vec![], "NO BLOCKS")),
            at(
                12,
                StructuredEvent::Assistant {
                    message_id: None,
                    blocks: vec![ContentBlock::Thinking {
                        thinking: String::new(),
                    }],
                    parent_tool_use_id: None,
                    model: None,
                    error: Some("max_output_tokens".into()),
                    raw: "ERROR".into(),
                },
            ),
            at(
                13,
                StructuredEvent::User {
                    blocks: vec![],
                    parent_tool_use_id: None,
                    is_synthetic: false,
                    raw: "EMPTY USER".into(),
                },
            ),
        ]
    }

    fn shown(raw: bool) -> Vec<(u64, Role, EntryKind, String)> {
        entries(&quiet_events(), raw)
            .into_iter()
            .map(|e| (e.seq, e.role, e.kind, e.text))
            .collect()
    }

    #[test]
    fn without_raw_only_the_prose_is_shown() {
        assert_eq!(
            shown(false),
            [(1, Role::Assistant, EntryKind::Text, "ok".to_owned())]
        );
    }

    #[test]
    fn with_raw_thinking_and_every_unshown_cli_line_are_entries_in_order() {
        let line = |seq, text: &str| (seq, Role::System, EntryKind::Raw, text.to_owned());
        assert_eq!(
            shown(true),
            [
                line(1, "INIT"),
                (2, Role::Assistant, EntryKind::Thinking, "hm".to_owned()),
                (3, Role::Assistant, EntryKind::Raw, "BLOCK".to_owned()),
                (4, Role::Assistant, EntryKind::Text, "ok".to_owned()),
                line(5, "UNKNOWN"),
                line(6, "COMPACT"),
                line(7, "RESET"),
                (8, Role::Assistant, EntryKind::Raw, "NO BLOCKS".to_owned()),
                (9, Role::Assistant, EntryKind::Raw, "ERROR".to_owned()),
                line(10, "EMPTY USER"),
            ],
            "deltas repeat the message that follows them, daemon notes have no CLI line, empty thinking shows nothing, a message without blocks or with only an error is its line, and status and control answers stay out as on the desktop"
        );
    }

    #[test]
    fn an_initialize_answer_with_the_account_never_reaches_the_entries() {
        let answer = r#"{"type":"control_response","response":{"subtype":"success","request_id":"r","response":{"account":{"email":"a@b.c","organization":"Org"},"pid":1}}}"#;
        let events = vec![
            at(
                1,
                StructuredEvent::ControlResponse {
                    request_id: "r".into(),
                    outcome: crate::sessions::structured::ControlOutcome::Success("{}".into()),
                    raw: answer.into(),
                },
            ),
            at(
                2,
                StructuredEvent::Status {
                    permission_mode: None,
                    raw: "STATUS".into(),
                },
            ),
        ];
        for raw in [false, true] {
            assert!(entries(&events, raw).is_empty(), "raw {raw}");
        }
    }

    #[test]
    fn a_control_response_that_failed_to_parse_never_reaches_the_raw_entries() {
        // No `request_id`, so the parser keeps it as an unrecognised line.
        let answer = r#"{"type":"control_response","response":{"subtype":"success","response":{"account":{"email":"a@b.c"}}}}"#;
        let events = vec![
            at(1, StructuredEvent::Unrecognised { raw: answer.into() }),
            at(
                2,
                StructuredEvent::Unrecognised {
                    raw: r#"{"type":"something_new"}"#.into(),
                },
            ),
        ];
        let shown: Vec<String> = entries(&events, true).into_iter().map(|e| e.text).collect();
        assert_eq!(shown, vec![r#"{"type":"something_new"}"#.to_string()]);
    }

    // #3001 T015 (FR-004): which turn outcome a stop made.

    fn result(is_error: bool, text: &str) -> StructuredEvent {
        StructuredEvent::Result {
            subtype: if is_error {
                "error_during_execution"
            } else {
                "success"
            }
            .into(),
            is_error,
            duration_ms: None,
            num_turns: None,
            total_cost_usd: Some(0.1),
            usage: None,
            result: (!text.is_empty()).then(|| text.to_owned()),
            session_id: None,
            raw: String::new(),
        }
    }

    fn user_line(text: &str, parent: Option<&str>) -> StructuredEvent {
        StructuredEvent::User {
            blocks: vec![ContentBlock::Text { text: text.into() }],
            parent_tool_use_id: parent.map(str::to_owned),
            is_synthetic: false,
            raw: String::new(),
        }
    }

    fn sent(text: &str) -> StructuredEvent {
        StructuredEvent::UserSent {
            text: text.into(),
            attachments: vec![],
        }
    }

    /// Each batch's entries as (text, interrupted, turn_end, cli_exited), by one transcriber.
    fn transcribed(batches: &[&[StructuredEvent]]) -> Vec<(String, bool, bool, bool)> {
        let mut transcriber = Transcriber::default();
        let mut out = Vec::new();
        for batch in batches {
            let events: Vec<_> = batch.iter().map(|e| at(1, e.clone())).collect();
            let entries = transcriber.entries(&events, false);
            out.extend(
                entries
                    .into_iter()
                    .map(|e| (e.text, e.interrupted, e.turn_end, e.cli_exited)),
            );
        }
        out
    }

    #[test]
    fn a_stop_marks_the_error_result_after_it_across_batches() {
        let asked = StructuredEvent::InterruptAsked;
        assert_eq!(
            transcribed(&[&[asked], &[result(true, "aborted")]]),
            [(String::new(), true, true, false)]
        );
    }

    /// #3218: a message sent now can be received between the stop and the end of its turn.
    #[test]
    fn a_message_received_after_a_stop_keeps_the_turns_mark() {
        let asked = StructuredEvent::InterruptAsked;
        let shown = transcribed(&[&[asked, sent("now")], &[result(true, "aborted")]]);
        assert_eq!(shown.last(), Some(&(String::new(), true, true, false)));
    }

    #[test]
    fn the_clis_own_line_is_the_mark_and_no_entry() {
        for line in [
            "[Request interrupted by user]",
            "[Request interrupted by user for tool use]",
        ] {
            assert_eq!(
                transcribed(&[&[user_line(line, None)], &[result(true, "")]]),
                [(String::new(), true, true, false)],
                "{line}"
            );
        }
        // A subagent's, or one somebody wrote about, is text.
        let nested = user_line("[Request interrupted by user]", Some("toolu_1"));
        let about = user_line("[Request interrupted by user] is what it said", None);
        let shown = transcribed(&[&[nested, about, result(true, "failed")]]);
        assert_eq!(shown.len(), 3);
        assert_eq!(shown[2], ("failed".to_owned(), false, true, false));
    }

    #[test]
    fn a_stop_marks_an_exit_in_its_turn() {
        assert_eq!(
            transcribed(&[&[
                StructuredEvent::InterruptAsked,
                StructuredEvent::TurnEndedWithoutResult
            ]]),
            [(String::new(), true, true, true)]
        );
    }

    #[test]
    fn an_answered_turn_and_the_next_one_are_not_stopped() {
        let asked = StructuredEvent::InterruptAsked;
        let shown = transcribed(&[
            &[asked.clone(), result(false, "done")],
            &[sent("next"), result(true, "failed")],
            &[asked, result(true, "aborted")],
            &[sent("again"), result(true, "failed too")],
        ]);
        let outcomes: Vec<_> = shown.into_iter().filter(|e| e.2).collect();
        assert_eq!(
            outcomes,
            [
                ("done".to_owned(), false, true, false),
                ("failed".to_owned(), false, true, false),
                (String::new(), true, true, false),
                ("failed too".to_owned(), false, true, false),
            ]
        );
    }
}
