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
    let text = text.strip_suffix('Z')?;
    let (date, time) = text.split_once('T')?;
    let mut date = date.splitn(3, '-').map(|n| n.parse::<u32>().ok());
    let (year, month, day) = (date.next()??, date.next()??, date.next()??);
    let (time, fraction) = time.split_once('.').unwrap_or((time, ""));
    let mut time = time.splitn(3, ':').map(|n| n.parse::<u8>().ok());
    let (hour, minute, second) = (time.next()??, time.next()??, time.next()??);
    let millis = format!("{fraction:0<3}").get(..3)?.parse::<i64>().ok()?;
    let month = time::Month::try_from(u8::try_from(month).ok()?).ok()?;
    let day = u8::try_from(day).ok()?;
    let date = time::Date::from_calendar_date(i32::try_from(year).ok()?, month, day).ok()?;
    let secs = date
        .with_hms(hour, minute, second)
        .ok()?
        .assume_utc()
        .unix_timestamp();
    Some(secs * 1_000 + millis)
}

fn number(value: &Value, key: &str) -> Option<u64> {
    value.get(key)?.as_u64()
}

/// The `modelUsage` of a `result` or a `cost-state`; without the two write kinds all writes
/// are `write_5m`.
pub fn reading_usage(model_usage: &Value) -> BTreeMap<String, Kinds> {
    let Some(models) = model_usage.as_object() else {
        return BTreeMap::new();
    };
    let mut by_model = BTreeMap::<String, Kinds>::new();
    for (model, u) in models {
        let figure = |key| number(u, key).unwrap_or(0);
        let short = number(u, "cacheCreationEphemeral5mInputTokens");
        let long = number(u, "cacheCreationEphemeral1hInputTokens");
        let (short, long) = (short.unwrap_or(0), long.unwrap_or(0));
        let sum = by_model.entry(model_name(model)).or_default();
        sum.input += figure("inputTokens");
        sum.write_5m += write_5m_of(figure("cacheCreationInputTokens"), short, long);
        sum.write_1h += long;
        sum.read += figure("cacheReadInputTokens");
        sum.output += figure("outputTokens");
    }
    by_model
}

/// A `modelUsage` key without its `[1m]`: the name the requests have. `canonicalModel` is not it,
/// for it can drop the date of the name.
fn model_name(key: &str) -> String {
    match key.split_once('[') {
        Some((name, rest)) if rest.ends_with(']') => name.to_string(),
        _ => key.to_string(),
    }
}

/// The five-minute writes: the named ones and what `total` holds above both kinds. That is all of
/// it without a breakdown, and also where the CLI writes both kinds as 0.
fn write_5m_of(total: u64, short: u64, long: u64) -> u64 {
    short + total.saturating_sub(short + long)
}

fn usage_of(usage: &Value) -> Option<Kinds> {
    let input = number(usage, "input_tokens")?;
    let output = number(usage, "output_tokens")?;
    let read = number(usage, "cache_read_input_tokens").unwrap_or(0);
    let creation = usage.get("cache_creation");
    let short = creation.and_then(|c| number(c, "ephemeral_5m_input_tokens"));
    let long = creation.and_then(|c| number(c, "ephemeral_1h_input_tokens"));
    let (short, write_1h) = (short.unwrap_or(0), long.unwrap_or(0));
    let total = number(usage, "cache_creation_input_tokens").unwrap_or(0);
    let write_5m = write_5m_of(total, short, write_1h);
    Some(Kinds {
        input,
        write_5m,
        write_1h,
        read,
        output,
    })
}

/// The `content` of a record's message.
pub fn content(record: &Value) -> Option<&Value> {
    record.get("message")?.get("content")
}

/// The blocks of a record's message; none when it is one string.
pub fn content_blocks(record: &Value) -> &[Value] {
    content(record)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The `tool_use` id a `<task-notification>` is about.
pub fn notified_call(record: &Value) -> Option<&str> {
    let text = content(record)?.as_str()?;
    if !text.starts_with("<task-notification>") {
        return None;
    }
    let (_, rest) = text.split_once("<tool-use-id>")?;
    Some(rest.split_once("</tool-use-id>")?.0)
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
        Self {
            copied,
            ..Self::default()
        }
    }

    /// In the order of their first records.
    pub fn requests(&self) -> &[Request] {
        &self.requests
    }

    /// The context ended: its last request is complete.
    pub fn end(&mut self) {
        if let Some(open) = self.open {
            self.requests[open].complete = true;
        }
    }

    /// Reads one whole line.
    pub fn read(&mut self, line: &str) -> Vec<Event> {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            return vec![Event::Unreadable];
        };
        let at = record
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(time_ms);
        match record.get("type").and_then(Value::as_str) {
            Some("assistant") => self.answer(&record, at),
            Some("user") => {
                self.fed_at = at.or(self.fed_at);
                let mut events: Vec<Event> = self
                    .ended_agents(&record)
                    .into_iter()
                    .map(Event::AgentEnded)
                    .collect();
                events.push(Event::Record(record));
                events
            }
            Some("attachment") => {
                self.fed_at = at.or(self.fed_at);
                vec![Event::Record(record)]
            }
            Some("system")
                if record.get("subtype").and_then(Value::as_str) == Some("compact_boundary") =>
            {
                let meta = &record["compactMetadata"];
                let preserved = meta["preservedMessages"]["uuids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                let trigger = meta["trigger"].as_str().unwrap_or_default().to_owned();
                vec![Event::Boundary { preserved, trigger }]
            }
            Some("cost-state") => vec![Event::CostState(reading_usage(&record["modelUsage"]))],
            _ => Vec::new(),
        }
    }

    fn ended_agents(&self, record: &Value) -> Vec<String> {
        if let Some(call) = notified_call(record) {
            return vec![call.to_owned()];
        }
        // A background call's first result only says that it was launched.
        if record["toolUseResult"]["isAsync"].as_bool() == Some(true) {
            return Vec::new();
        }
        content_blocks(record)
            .iter()
            .filter(|b| b["type"] == "tool_result")
            .filter_map(|b| b["tool_use_id"].as_str())
            .filter(|id| self.agent_calls.contains(*id))
            .map(str::to_owned)
            .collect()
    }

    fn answer(&mut self, record: &Value, at: Option<i64>) -> Vec<Event> {
        let message = &record["message"];
        if message["model"] == "<synthetic>" || record["isApiErrorMessage"] == true {
            return Vec::new();
        }
        let id = message["id"]
            .as_str()
            .or_else(|| record["requestId"].as_str());
        let (Some(id), Some(usage)) = (id, usage_of(&message["usage"])) else {
            return vec![Event::Unreadable];
        };
        // The CLI zeroes these four for a request it copies to a fork, and may leave the
        // write kinds below them.
        let written = number(&message["usage"], "cache_creation_input_tokens").unwrap_or(0);
        if usage.input + usage.output + usage.read + written == 0 {
            return Vec::new();
        }
        let (index, event) = match self.by_id.get(id) {
            Some(&index) => (index, Event::Grown(index)),
            None => {
                self.end();
                let index = self.requests.len();
                self.requests.push(Request {
                    id: id.to_owned(),
                    at: self.fed_at.or(at).unwrap_or(0),
                    last_at: at.unwrap_or(0),
                    model: message["model"].as_str().unwrap_or_default().to_owned(),
                    effort: record["effort"].as_str().map(str::to_owned),
                    usage,
                    uuids: Vec::new(),
                    calls: Vec::new(),
                    copied: self.copied.contains(id),
                    complete: false,
                });
                self.by_id.insert(id.to_owned(), index);
                self.open = Some(index);
                (index, Event::Begun(index))
            }
        };
        let request = &mut self.requests[index];
        if usage.output >= request.usage.output {
            request.usage = usage;
        }
        request.last_at = at.map_or(request.last_at, |at| at.max(request.last_at));
        if let Some(uuid) = record["uuid"].as_str() {
            request.uuids.push(uuid.to_owned());
        }
        for block in content_blocks(record) {
            if block["type"] != "tool_use" {
                continue;
            }
            let (Some(id), Some(name)) = (block["id"].as_str(), block["name"].as_str()) else {
                continue;
            };
            if request.calls.iter().any(|c| c.id == id) {
                continue;
            }
            if name == "Agent" {
                self.agent_calls.insert(id.to_owned());
            }
            request.calls.push(Call {
                id: id.to_owned(),
                name: name.to_owned(),
                input: block["input"].clone(),
            });
        }
        vec![event]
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
        record["message"]["content"] =
            json!([{"type": "tool_use", "id": id, "name": name, "input": {}}]);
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
                user(
                    T1,
                    json!([{"type": "tool_result", "tool_use_id": "t", "content": "x"}]),
                ),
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
        record["message"]["usage"]
            .as_object_mut()
            .unwrap()
            .remove("cache_creation");
        r.read(&record.to_string());
        let u = r.requests()[1].usage;
        assert_eq!((u.write_5m, u.write_1h), (7, 0));
        // The CLI writes both kinds as 0 when the API names only their sum (seen by the smoke check).
        let mut record: Value = serde_json::from_str(&answer("m3", 1, T0)).unwrap();
        record["message"]["usage"]["cache_creation"] =
            json!({"ephemeral_5m_input_tokens": 0, "ephemeral_1h_input_tokens": 0});
        r.read(&record.to_string());
        let u = r.requests()[2].usage;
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
        let mut zeroed: Value = serde_json::from_str(&answer("d", 0, T0)).unwrap();
        for key in [
            "input_tokens",
            "cache_read_input_tokens",
            "cache_creation_input_tokens",
        ] {
            zeroed["message"]["usage"][key] = json!(0);
        }
        let mut r = Reader::default();
        for line in [synthetic, error, empty, zeroed] {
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
        let result = user(
            T1,
            json!([{"type": "tool_result", "tool_use_id": "t1", "content": "done"}]),
        );
        let mut r = Reader::default();
        r.read(&call("t1", "Agent"));
        assert_eq!(r.read(&result)[0], Event::AgentEnded("t1".into()));
        // A background call's first result only says that it was launched.
        let mut launched: Value = serde_json::from_str(&result).unwrap();
        launched["toolUseResult"] = json!({"isAsync": true});
        assert!(matches!(
            r.read(&launched.to_string())[..],
            [Event::Record(_)]
        ));
        let done = user(
            T2,
            json!("<task-notification>\n<tool-use-id>t1</tool-use-id>\n</task-notification>"),
        );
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
        let attachment =
            json!({"type": "attachment", "timestamp": T1, "attachment": {"type": "date"}});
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
            "old": {"inputTokens": 1, "outputTokens": 2, "cacheCreationInputTokens": 9},
            "zeros": {"cacheCreationInputTokens": 9, "cacheCreationEphemeral5mInputTokens": 0,
                "cacheCreationEphemeral1hInputTokens": 0}}});
        let events = Reader::default().read(&line.to_string());
        let [Event::CostState(usage)] = &events[..] else {
            panic!("{events:?}");
        };
        let new = Kinds {
            input: 1,
            write_5m: 4,
            write_1h: 5,
            read: 3,
            output: 2,
        };
        assert_eq!(usage["new"], new);
        assert_eq!((usage["old"].write_5m, usage["old"].write_1h), (9, 0));
        assert_eq!(usage["zeros"].write_5m, 9);
    }

    #[test]
    fn a_context_window_suffix_is_no_part_of_the_models_name() {
        let usage = reading_usage(&json!({
            "claude-opus-4-8[1m]": {"inputTokens": 1, "outputTokens": 2},
            "claude-opus-4-8": {"inputTokens": 10, "cacheReadInputTokens": 5}}));
        let opus = Kinds {
            input: 11,
            write_5m: 0,
            write_1h: 0,
            read: 5,
            output: 2,
        };
        assert_eq!(usage, BTreeMap::from([("claude-opus-4-8".into(), opus)]));
    }
}
