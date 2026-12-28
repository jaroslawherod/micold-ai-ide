//! A transcript's lines as requests and records (contracts/analysis.md §1). One [`Reader`] reads
//! one context: the conversation, or one subagent.

use super::Kinds;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// One call of a tool in an answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub input: Value,
}

/// One request: the records of one message id.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub id: String,
    /// *Made at*, Unix ms.
    pub at: i64,
    /// The time of its latest record.
    pub last_at: i64,
    pub model: String,
    pub effort: Option<String>,
    /// The figures of the record with the most output.
    pub usage: Kinds,
    pub uuids: Vec<String>,
    pub calls: Vec<Call>,
    /// An older conversation on this daemon has it: it gives no record.
    pub copied: bool,
    /// The next request of its context began, or the context ended.
    pub complete: bool,
}

/// What a line gives.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The first record of a request; the one before it is complete.
    Begun(usize),
    /// Another record of it.
    Grown(usize),
    /// A `user` or `attachment` record.
    Record(Value),
    /// A `compact_boundary`.
    Boundary {
        preserved: Vec<String>,
        trigger: String,
    },
    /// The reading of a `cost-state`.
    CostState(BTreeMap<String, Kinds>),
    /// The record holds the end of the subagent of this `Agent` call.
    AgentEnded(String),
    /// Not JSON, or an answer without usable figures.
    Unreadable,
}

/// The time of a record, Unix ms.
pub fn time_ms(text: &str) -> Option<i64> {
        todo!()
    }

fn number(value: &Value, key: &str) -> Option<u64> {
        todo!()
    }

/// The `modelUsage` of a `result` or a `cost-state`; without the two write kinds all writes
/// are `write_5m`.
pub fn reading_usage(model_usage: &Value) -> BTreeMap<String, Kinds> {
        todo!()
    }

fn usage_of(usage: &Value) -> Option<Kinds> {
        todo!()
    }

/// The `content` of a record's message.
pub fn content(record: &Value) -> Option<&Value> {
        todo!()
    }

/// The blocks of a record's message; none when it is one string.
pub fn content_blocks(record: &Value) -> &[Value] {
        todo!()
    }

/// The `tool_use` id a `<task-notification>` is about.
pub fn notified_call(record: &Value) -> Option<&str> {
        todo!()
    }

/// Reads one context's lines.
#[derive(Debug, Clone, Default)]
pub struct Reader {
    requests: Vec<Request>,
    by_id: HashMap<String, usize>,
    /// The request the last assistant records belong to.
    open: Option<usize>,
    /// The time of the last `user` or `attachment` record.
    fed_at: Option<i64>,
    copied: BTreeSet<String>,
    agent_calls: BTreeSet<String>,
}

impl Reader {
    /// `copied`: the request ids of the older conversations of this daemon.
    pub fn new(copied: BTreeSet<String>) -> Self {
        todo!()
    }

    /// In the order of their first records.
    pub fn requests(&self) -> &[Request] {
        todo!()
    }

    /// The context ended: its last request is complete.
    pub fn end(&mut self) {
        todo!()
    }

    /// Reads one whole line.
    pub fn read(&mut self, line: &str) -> Vec<Event> {
        todo!()
    }

    fn ended_agents(&self, record: &Value) -> Vec<String> {
        todo!()
    }

    fn answer(&mut self, record: &Value, at: Option<i64>) -> Vec<Event> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const T0: &str = "2026-12-28T10:00:00.000Z";
    const T1: &str = "2026-12-28T10:00:01.500Z";
    const T2: &str = "2026-12-28T10:00:02.000Z";

    fn answer(id: &str, output: u64, at: &str) -> String {
        json!({"type": "assistant", "timestamp": at, "effort": "high", "uuid": format!("u-{id}-{output}"),
            "message": {"id": id, "model": "m", "content": [], "usage": {
                "input_tokens": 3, "cache_read_input_tokens": 10, "output_tokens": output,
                "cache_creation_input_tokens": 7,
                "cache_creation": {"ephemeral_5m_input_tokens": 3, "ephemeral_1h_input_tokens": 4}}}})
        .to_string()
    }

    fn user(at: &str, content: Value) -> String {
        json!({"type": "user", "timestamp": at, "message": {"role": "user", "content": content}})
            .to_string()
    }

    fn call(id: &str, name: &str) -> String {
        let mut record: Value = serde_json::from_str(&answer("m1", 5, T0)).unwrap();
        record["message"]["content"] = json!([{"type": "tool_use", "id": id, "name": name, "input": {}}]);
        record.to_string()
    }

    fn read_all(reader: &mut Reader, lines: &[String]) -> Vec<Event> {
        lines.iter().flat_map(|l| reader.read(l)).collect()
    }

    #[test]
    fn records_of_one_id_are_one_request_with_the_largest_output_also_behind_a_tool_result() {
        let mut r = Reader::default();
        let events = read_all(
            &mut r,
            &[
                answer("m1", 1, T0),
                user(T1, json!([{"type": "tool_result", "tool_use_id": "t", "content": "x"}])),
                answer("m1", 900, T2),
                answer("m1", 30, T2),
            ],
        );
        assert_eq!(events[0], Event::Begun(0));
        assert_eq!(events[2], Event::Grown(0));
        assert_eq!(r.requests().len(), 1);
        let q = &r.requests()[0];
        assert_eq!(q.usage.output, 900);
        assert_eq!(q.effort.as_deref(), Some("high"));
        assert_eq!(q.uuids.len(), 3);
        assert_eq!(q.at, time_ms(T0).unwrap());
        assert_eq!(q.last_at, time_ms(T2).unwrap());
    }

    #[test]
    fn a_time_is_read_to_the_millisecond() {
        assert_eq!(time_ms("1970-01-01T00:00:01.5Z"), Some(1_500));
        assert_eq!(time_ms(T1).unwrap() - time_ms(T0).unwrap(), 1_500);
        assert_eq!(time_ms("yesterday"), None);
    }

    #[test]
    fn without_a_message_id_the_request_id_is_taken() {
        let mut record: Value = serde_json::from_str(&answer("x", 1, T0)).unwrap();
        record["message"].as_object_mut().unwrap().remove("id");
        record["requestId"] = json!("req_1");
        let mut r = Reader::default();
        r.read(&record.to_string());
        assert_eq!(r.requests()[0].id, "req_1");
    }

    #[test]
    fn the_two_write_kinds_are_apart_and_without_them_all_is_for_five_minutes() {
        let mut r = Reader::default();
        r.read(&answer("m1", 1, T0));
        let u = r.requests()[0].usage;
        assert_eq!((u.input, u.write_5m, u.write_1h, u.read), (3, 3, 4, 10));
        let mut record: Value = serde_json::from_str(&answer("m2", 1, T0)).unwrap();
        record["message"]["usage"].as_object_mut().unwrap().remove("cache_creation");
        r.read(&record.to_string());
        let u = r.requests()[1].usage;
        assert_eq!((u.write_5m, u.write_1h), (7, 0));
    }

    #[test]
    fn synthetic_error_and_empty_answers_are_skipped_without_a_mark() {
        let mut synthetic: Value = serde_json::from_str(&answer("a", 1, T0)).unwrap();
        synthetic["message"]["model"] = json!("<synthetic>");
        let mut error: Value = serde_json::from_str(&answer("b", 1, T0)).unwrap();
        error["isApiErrorMessage"] = json!(true);
        let empty = json!({"type": "assistant", "message": {"id": "c", "model": "m",
            "usage": {"input_tokens": 0, "output_tokens": 0}}});
        let mut r = Reader::default();
        for line in [synthetic, error, empty] {
            assert_eq!(r.read(&line.to_string()), vec![]);
        }
        assert!(r.requests().is_empty());
    }

    #[test]
    fn a_request_is_complete_when_the_next_began_or_the_context_ended() {
        let mut r = Reader::default();
        r.read(&answer("m1", 1, T0));
        assert!(!r.requests()[0].complete);
        r.read(&answer("m2", 1, T1));
        assert!(r.requests()[0].complete);
        assert!(!r.requests()[1].complete);
        r.end();
        assert!(r.requests()[1].complete);
    }

    #[test]
    fn a_foreground_result_and_a_task_notification_end_a_subagent() {
        let result = user(T1, json!([{"type": "tool_result", "tool_use_id": "t1", "content": "done"}]));
        let mut r = Reader::default();
        r.read(&call("t1", "Agent"));
        assert_eq!(r.read(&result)[0], Event::AgentEnded("t1".into()));
        // A background call's first result only says that it was launched.
        let mut launched: Value = serde_json::from_str(&result).unwrap();
        launched["toolUseResult"] = json!({"isAsync": true});
        assert!(matches!(r.read(&launched.to_string())[..], [Event::Record(_)]));
        let done = user(T2, json!("<task-notification>\n<tool-use-id>t1</tool-use-id>\n</task-notification>"));
        assert_eq!(r.read(&done)[0], Event::AgentEnded("t1".into()));
        // The result of another tool ends nothing.
        let mut r = Reader::default();
        r.read(&call("t1", "Bash"));
        assert!(matches!(r.read(&result)[..], [Event::Record(_)]));
    }

    #[test]
    fn a_request_is_made_at_the_time_of_what_fed_it_else_its_own() {
        let mut r = Reader::default();
        r.read(&answer("m1", 1, T2));
        assert_eq!(r.requests()[0].at, time_ms(T2).unwrap());
        r.read(&user(T0, json!("hi")));
        let attachment = json!({"type": "attachment", "timestamp": T1, "attachment": {"type": "date"}});
        r.read(&attachment.to_string());
        r.read(&answer("m2", 1, T2));
        assert_eq!(r.requests()[1].at, time_ms(T1).unwrap());
    }

    #[test]
    fn an_id_of_an_older_conversation_is_copied() {
        let mut r = Reader::new(BTreeSet::from(["m1".to_owned()]));
        r.read(&answer("m1", 1, T0));
        r.read(&answer("m2", 1, T0));
        assert!(r.requests()[0].copied);
        assert!(!r.requests()[1].copied);
    }

    #[test]
    fn a_line_that_is_no_json_or_has_no_figures_is_unreadable_and_an_unknown_type_is_not() {
        let mut r = Reader::default();
        assert_eq!(r.read("{\"type\":"), vec![Event::Unreadable]);
        let no_usage = json!({"type": "assistant", "message": {"id": "m", "model": "m"}});
        assert_eq!(r.read(&no_usage.to_string()), vec![Event::Unreadable]);
        assert_eq!(r.read("{\"type\":\"atis-latch\"}"), vec![]);
        r.read(&answer("m1", 1, T0));
        assert_eq!(r.requests().len(), 1);
    }

    #[test]
    fn a_compact_boundary_names_the_preserved_messages() {
        let line = json!({"type": "system", "subtype": "compact_boundary", "compactMetadata": {
            "trigger": "manual", "preservedMessages": {"uuids": ["a", "b"]}}});
        let events = Reader::default().read(&line.to_string());
        let expected = Event::Boundary {
            preserved: vec!["a".into(), "b".into()],
            trigger: "manual".into(),
        };
        assert_eq!(events, vec![expected]);
    }

    #[test]
    fn a_cost_state_is_a_reading_also_without_the_two_write_kinds() {
        let line = json!({"type": "cost-state", "modelUsage": {
            "new": {"inputTokens": 1, "outputTokens": 2, "cacheReadInputTokens": 3,
                "cacheCreationInputTokens": 9, "cacheCreationEphemeral5mInputTokens": 4,
                "cacheCreationEphemeral1hInputTokens": 5},
            "old": {"inputTokens": 1, "outputTokens": 2, "cacheCreationInputTokens": 9}}});
        let events = Reader::default().read(&line.to_string());
        let [Event::CostState(usage)] = &events[..] else {
            panic!("{events:?}");
        };
        let new = Kinds { input: 1, write_5m: 4, write_1h: 5, read: 3, output: 2 };
        assert_eq!(usage["new"], new);
        assert_eq!((usage["old"].write_5m, usage["old"].write_1h), (9, 0));
    }
}
