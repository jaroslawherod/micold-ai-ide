//! A structured session's event history (data-model *EventHistory*, research R5, FR-018).
//!
//! Kept by the daemon in memory, per session, outside the live process, so a stop and start
//! within one daemon keeps it (FR-021a). Bounded by both an event count and the retained line
//! text: a count alone does not bound multi-MiB tool results, bytes alone let thousands of tiny
//! deltas pile up. Eviction drops the oldest events and counts them in `omitted`.

use std::collections::VecDeque;

use super::{SequencedEvent, StructuredEvent};

/// The most events a history retains.
pub const MAX_EVENTS: usize = 5_000;
/// The most line text, in bytes, a history retains.
pub const MAX_BYTES: usize = 64 * 1024 * 1024;

/// Whether `events` end inside a turn: the last of the events that carry a turn is a message sent
/// or a tool's answer (the agent had yet to go on), or an agent message ending in a call (its
/// answer never came). A message of text alone may be the end of a turn.
fn ends_mid_turn(events: &[StructuredEvent]) -> bool {
    use super::ContentBlock;
    let last = events.iter().rev().find(|e| {
        matches!(
            e,
            StructuredEvent::Assistant { .. }
                | StructuredEvent::User { .. }
                | StructuredEvent::UserSent { .. }
                | StructuredEvent::Result { .. }
                | StructuredEvent::TurnEndedWithoutResult
        )
    });
    // A stop after which the turn did not end: its mark would pass to the next turn (#3218).
    let ended = |e: &&StructuredEvent| {
        matches!(
            e,
            StructuredEvent::Result { .. } | StructuredEvent::TurnEndedWithoutResult
        )
    };
    let mut open = events.iter().rev().take_while(|e| !ended(e));
    let stopped = open.any(|e| matches!(e, StructuredEvent::InterruptAsked));
    match last {
        _ if stopped => true,
        Some(StructuredEvent::User { .. } | StructuredEvent::UserSent { .. }) => true,
        Some(StructuredEvent::Assistant { blocks, .. }) => {
            matches!(blocks.last(), Some(ContentBlock::ToolUse { .. }))
        }
        _ => false,
    }
}

/// The bounded, sequenced history of one structured session.
#[derive(Debug)]
pub struct EventHistory {
    events: VecDeque<SequencedEvent>,
    next_seq: u64,
    bytes: usize,
    omitted: u64,
    max_events: usize,
    max_bytes: usize,
}

impl Default for EventHistory {
    fn default() -> Self {
        Self::with_bounds(MAX_EVENTS, MAX_BYTES)
    }
}

impl EventHistory {
    /// An empty history with the default bounds.
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty history bounded by `max_events` events and `max_bytes` bytes of line text.
    pub fn with_bounds(max_events: usize, max_bytes: usize) -> Self {
        Self {
            events: VecDeque::new(),
            next_seq: 0,
            bytes: 0,
            omitted: 0,
            max_events,
            max_bytes,
        }
    }

    /// A history rebuilt from a saved one (research R14): `events` are the retained ones, oldest
    /// first, after `omitted` evicted; they are numbered from `omitted`, so the next append gets
    /// `omitted + events.len()`. Applies the given bounds, evicting further (and counting it in
    /// `omitted`) when they are lower than the ones the file was saved under.
    pub fn restored_with_bounds(
        omitted: u64,
        events: Vec<StructuredEvent>,
        max_events: usize,
        max_bytes: usize,
    ) -> Self {
        let mut history = Self::with_bounds(max_events, max_bytes);
        history.omitted = omitted;
        history.next_seq = omitted;
        let cut_off = ends_mid_turn(&events);
        for event in events {
            history.append(event);
        }
        // Nothing runs behind a restored history: a turn it ends in is over, and its calls without
        // a result will get none (2487), as for a process that exited mid-turn.
        if cut_off {
            history.append(StructuredEvent::TurnEndedWithoutResult);
        }
        history
    }

    /// [`Self::restored_with_bounds`] under the default bounds.
    pub fn restored(omitted: u64, events: Vec<StructuredEvent>) -> Self {
        Self::restored_with_bounds(omitted, events, MAX_EVENTS, MAX_BYTES)
    }

    /// The `seq` the next append gets; `omitted + len` of the history.
    pub fn next_seq(&self) -> u64 {
        self.next_seq
    }

    /// Append `event` under the next `seq`, evict the oldest events while over a bound, and
    /// return the sequenced event.
    pub fn append(&mut self, event: StructuredEvent) -> SequencedEvent {
        let sequenced = SequencedEvent {
            seq: self.next_seq,
            event,
        };
        self.next_seq += 1;
        self.bytes += sequenced.event.text_len();
        self.events.push_back(sequenced.clone());
        while self.events.len() > self.max_events || self.bytes > self.max_bytes {
            let Some(old) = self.events.pop_front() else {
                break;
            };
            self.bytes -= old.event.text_len();
            self.omitted += 1;
        }
        sequenced
    }

    /// The held events, oldest first, without copying them.
    pub fn iter(&self) -> std::collections::vec_deque::Iter<'_, SequencedEvent> {
        self.events.iter()
    }

    /// How many events were evicted, and the retained events, oldest first.
    pub fn snapshot(&self) -> (u64, Vec<SequencedEvent>) {
        (self.omitted, self.events.iter().cloned().collect())
    }

    /// The retained line text, in bytes.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// How many events were evicted.
    pub fn omitted(&self) -> u64 {
        self.omitted
    }

    /// How many events are retained.
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Whether no event is retained.
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::structured::ContentBlock;

    fn line(text: &str) -> StructuredEvent {
        StructuredEvent::Unreadable {
            text: text.to_owned(),
        }
    }

    fn seqs(history: &EventHistory) -> Vec<u64> {
        history.snapshot().1.iter().map(|e| e.seq).collect()
    }

    #[test]
    fn append_assigns_seq_from_zero_strictly_increasing() {
        let mut history = EventHistory::new();
        let first = history.append(line("a"));
        let second = history.append(line("b"));
        let third = history.append(StructuredEvent::TurnEndedWithoutResult);
        assert_eq!((first.seq, second.seq, third.seq), (0, 1, 2));
        assert_eq!(seqs(&history), vec![0, 1, 2]);
        assert_eq!(history.snapshot().1[1].event, line("b"));
    }

    #[test]
    fn the_oldest_events_are_evicted_past_the_event_bound_and_counted() {
        let mut history = EventHistory::with_bounds(3, usize::MAX);
        for text in ["a", "b", "c", "d", "e"] {
            history.append(line(text));
        }
        let (omitted, events) = history.snapshot();
        assert_eq!(omitted, 2);
        assert_eq!(
            events.iter().map(|e| e.seq).collect::<Vec<_>>(),
            vec![2, 3, 4]
        );
        assert_eq!(events[0].event, line("c"));
    }

    #[test]
    fn the_oldest_events_are_evicted_past_the_byte_bound_and_counted() {
        let mut history = EventHistory::with_bounds(usize::MAX, 10);
        history.append(line("aaaa"));
        history.append(line("bbbb"));
        assert_eq!((history.bytes(), history.omitted()), (8, 0));
        history.append(line("cccc"));
        assert_eq!((history.bytes(), history.omitted()), (8, 1));
        assert_eq!(seqs(&history), vec![1, 2]);
    }

    #[test]
    fn bytes_track_the_retained_line_text_of_every_variant() {
        let mut history = EventHistory::new();
        history.append(line("12345"));
        history.append(StructuredEvent::Unrecognised {
            raw: "{\"x\":1}".to_owned(),
        });
        history.append(StructuredEvent::TurnEndedWithoutResult);
        assert_eq!(history.bytes(), 5 + 7);
    }

    #[test]
    fn an_event_larger_than_the_byte_bound_evicts_everything_including_itself() {
        let mut history = EventHistory::with_bounds(usize::MAX, 4);
        history.append(line("ab"));
        history.append(line("too long"));
        assert_eq!(
            (history.len(), history.bytes(), history.omitted()),
            (0, 0, 2)
        );
        assert_eq!(history.append(line("c")).seq, 2);
    }

    #[test]
    fn the_default_bounds_are_five_thousand_events_and_64_mib() {
        assert_eq!(MAX_EVENTS, 5_000);
        assert_eq!(MAX_BYTES, 64 * 1024 * 1024);
        let mut history = EventHistory::new();
        for _ in 0..MAX_EVENTS + 1 {
            history.append(line(""));
        }
        assert_eq!((history.len(), history.omitted()), (MAX_EVENTS, 1));
    }

    #[test]
    fn a_restored_history_numbers_its_events_from_the_omitted_count() {
        let mut history = EventHistory::restored(10, vec![line("a"), line("b")]);
        assert_eq!(
            (history.omitted(), history.len(), history.next_seq()),
            (10, 2, 12)
        );
        assert_eq!(seqs(&history), vec![10, 11]);
        assert_eq!(history.append(line("c")).seq, 12);
    }

    #[test]
    fn an_empty_restored_history_continues_after_the_omitted_ones() {
        let mut history = EventHistory::restored(4, vec![]);
        assert_eq!(history.append(line("a")).seq, 4);
    }

    #[test]
    fn lower_bounds_evict_a_restored_history_further_and_count_it() {
        let history = EventHistory::restored_with_bounds(
            5,
            vec![line("a"), line("b"), line("c"), line("d")],
            2,
            usize::MAX,
        );
        assert_eq!((history.omitted(), history.next_seq()), (7, 9));
        assert_eq!(seqs(&history), vec![7, 8]);
        let by_bytes = EventHistory::restored_with_bounds(
            0,
            vec![line("aaaa"), line("bbbb"), line("cccc")],
            usize::MAX,
            8,
        );
        assert_eq!((by_bytes.omitted(), seqs(&by_bytes)), (1, vec![1, 2]));
    }
    fn assistant(blocks: Vec<ContentBlock>) -> StructuredEvent {
        StructuredEvent::Assistant {
            message_id: None,
            blocks,
            parent_tool_use_id: None,
            model: None,
            error: None,
            raw: String::new(),
        }
    }

    fn ask_call() -> StructuredEvent {
        assistant(vec![ContentBlock::ToolUse {
            id: "q1".into(),
            name: "AskUserQuestion".into(),
            input: "{}".into(),
        }])
    }

    fn user_sent() -> StructuredEvent {
        StructuredEvent::UserSent {
            text: "go".into(),
            attachments: vec![],
        }
    }

    fn kinds(history: &EventHistory) -> Vec<bool> {
        history
            .iter()
            .map(|e| matches!(e.event, StructuredEvent::TurnEndedWithoutResult))
            .collect()
    }

    /// The mark of a stop ends with its turn, also when the agent's text came last, or when the
    /// turn was opened for a message sent now that nothing says was received (#3218).
    #[test]
    fn a_restored_history_cut_off_after_a_stop_ends_its_turn() {
        let text = super::super::parse_line(
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"hi"}]}}"#,
        );
        let last = |events: Vec<StructuredEvent>| {
            let history = EventHistory::restored(0, events);
            history.events.back().expect("not empty").event.clone()
        };
        let asked = StructuredEvent::InterruptAsked;
        for events in [
            vec![text.clone(), asked.clone()],
            vec![asked.clone(), text.clone()],
            vec![StructuredEvent::TurnEndedWithoutResult, asked.clone()],
        ] {
            assert_eq!(last(events), StructuredEvent::TurnEndedWithoutResult);
        }
        let ended = StructuredEvent::TurnEndedWithoutResult;
        assert_eq!(last(vec![asked, ended, text.clone()]), text);
    }

    /// 2487: a restored history ends with the turn its process died in: an unanswered call shows
    /// as running forever, with no prompt to answer, unless the history says the turn ended.
    #[test]
    fn a_restored_history_cut_off_at_a_call_ends_its_turn() {
        let history = EventHistory::restored(0, vec![user_sent(), ask_call()]);
        assert_eq!(kinds(&history), vec![false, false, true]);
        let after_result =
            EventHistory::restored(0, vec![user_sent(), ask_call(), tool_result("q1")]);
        assert_eq!(kinds(&after_result), vec![false, false, false, true]);
    }

    #[test]
    fn a_restored_history_of_finished_turns_gets_no_note() {
        let text = assistant(vec![ContentBlock::Text { text: "hi".into() }]);
        for events in [
            vec![],
            vec![user_sent(), text.clone()],
            vec![
                user_sent(),
                ask_call(),
                StructuredEvent::TurnEndedWithoutResult,
            ],
            vec![
                user_sent(),
                ask_call(),
                StructuredEvent::TurnEndedWithoutResult,
                StructuredEvent::InterruptAsked,
            ],
        ] {
            let n = events.len();
            assert_eq!(EventHistory::restored(0, events).len(), n);
        }
    }

    fn tool_result(id: &str) -> StructuredEvent {
        StructuredEvent::User {
            blocks: vec![ContentBlock::ToolResult {
                tool_use_id: id.into(),
                content: "x".into(),
                is_error: false,
            }],
            parent_tool_use_id: None,
            is_synthetic: false,
            raw: String::new(),
        }
    }
}
