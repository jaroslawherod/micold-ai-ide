//! Masking the tokens a session was handed in the text the system stores or relays (#2816, FR-017).
//!
//! A match is overwritten with the same number of `*`, so an offset into the text stays valid and
//! a JSON line stays JSON: the transcript of an AI CLI can be masked in place while the CLI appends
//! to it. This is best effort: a value the agent encodes, splits or writes to a file is not found.

use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;

use serde::{de::DeserializeOwned, Serialize};

use crate::access::scoped_credential::SecretToken;
use crate::sessions::structured::{Delta, StructuredEvent};

/// The shortest value that is masked. A GitHub token has 40 characters or more; a few characters
/// would match ordinary text and could break the JSON around it.
pub const MIN_LEN: usize = 8;

/// The values to mask. Holds secrets: it has no `Debug` that shows one, and is kept in memory only.
#[derive(Clone, Default)]
pub struct SecretMask {
    /// Every form a value takes in text: as it is, and as a JSON string holds it when that differs.
    forms: Vec<Vec<u8>>,
}

impl std::fmt::Debug for SecretMask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SecretMask({} forms)", self.forms.len())
    }
}

impl SecretMask {
    /// Masks `value` too. One shorter than [`MIN_LEN`] is left out.
    pub fn add(&mut self, value: &SecretToken) {
        let value = value.expose();
        if value.len() < MIN_LEN {
            return;
        }
        self.add_form(value.as_bytes());
        // A JSON string holds a quote or a backslash with another backslash before it.
        if let Ok(quoted) = serde_json::to_string(value) {
            self.add_form(&quoted.as_bytes()[1..quoted.len() - 1]);
        }
    }

    fn add_form(&mut self, form: &[u8]) {
        if !self.forms.iter().any(|known| known == form) {
            self.forms.push(form.to_vec());
        }
    }

    /// Whether nothing is masked.
    pub fn is_empty(&self) -> bool {
        self.forms.is_empty()
    }

    /// The length of the longest value: how far a search goes back to find one cut in two.
    pub fn longest(&self) -> usize {
        self.forms.iter().map(Vec::len).max().unwrap_or(0)
    }

    /// Where `text` holds a value: in order, apart from each other. Matches that overlap or touch
    /// are one range.
    pub fn find(&self, text: &[u8]) -> Vec<Range<usize>> {
        let mut found: Vec<Range<usize>> = Vec::new();
        for form in &self.forms {
            found.extend(
                text.windows(form.len())
                    .enumerate()
                    .filter(|(_, window)| window[0] == form[0] && window == form)
                    .map(|(start, _)| start..start + form.len()),
            );
        }
        found.sort_by_key(|range| range.start);
        let mut merged: Vec<Range<usize>> = Vec::new();
        for range in found {
            match merged.last_mut() {
                Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
                _ => merged.push(range),
            }
        }
        merged
    }

    /// Where `text` holds a value, or ends with the first [`MIN_LEN`] characters or more of one.
    fn find_begun(&self, text: &[u8]) -> Vec<Range<usize>> {
        let mut found = self.find(text);
        if text.len() < MIN_LEN {
            return found;
        }
        for form in &self.forms {
            let first = text.len().saturating_sub(form.len() - 1);
            let begun =
                (first..=text.len() - MIN_LEN).find(|start| form.starts_with(&text[*start..]));
            found.extend(begun.map(|start| start..text.len()));
        }
        found
    }

    /// `text` with every value masked, its length unchanged.
    pub fn apply<'a>(&self, text: &'a str) -> Cow<'a, str> {
        let found = self.find(text.as_bytes());
        if found.is_empty() {
            return Cow::Borrowed(text);
        }
        let mut masked = String::with_capacity(text.len());
        let mut done = 0;
        // A match starts and ends where a whole value does, so never inside a character.
        for range in found {
            masked.push_str(&text[done..range.start]);
            masked.push_str(&"*".repeat(range.len()));
            done = range.end;
        }
        masked.push_str(&text[done..]);
        Cow::Owned(masked)
    }

    /// [`Self::apply`] over the rows of a terminal: a value the terminal broke over two rows or more
    /// is masked in each.
    pub fn apply_rows(&self, rows: Vec<String>) -> Vec<String> {
        let whole = rows.concat();
        let Cow::Owned(masked) = self.apply(&whole) else {
            return rows;
        };
        // As long as it was, and all `*` where a value was: each row ends where it did.
        let mut at = 0;
        let row = |row: &String| {
            let from = at;
            at += row.len();
            masked[from..at].to_owned()
        };
        rows.iter().map(row).collect()
    }

    /// `value` with every string in it masked. What does not read back is returned as it was.
    pub fn apply_to<T: Serialize + DeserializeOwned>(&self, value: T) -> T {
        if self.is_empty() {
            return value;
        }
        let Ok(text) = serde_json::to_string(&value) else {
            return value;
        };
        match self.apply(&text) {
            Cow::Borrowed(_) => value,
            Cow::Owned(masked) => serde_json::from_str(&masked).unwrap_or(value),
        }
    }
}

/// Masks a structured session's events one after another. What a model writes arrives in pieces, so
/// a value in one of these is masked from its first [`MIN_LEN`] characters on, before the rest of it
/// is there.
#[derive(Default)]
pub struct EventMask {
    /// The end of the text so far of each block being written, by its agent and its place.
    written: HashMap<(Option<String>, Option<u64>), String>,
}

impl EventMask {
    /// `event` with every value of `mask` masked.
    pub fn apply(&mut self, mask: &SecretMask, event: StructuredEvent) -> StructuredEvent {
        if mask.is_empty() {
            return event;
        }
        let StructuredEvent::StreamDelta {
            event_type,
            index,
            delta,
            parent_tool_use_id,
            raw,
        } = event
        else {
            return mask.apply_to(event);
        };
        let block = (parent_tool_use_id.clone(), index);
        let (mut delta, mut raw) = (delta, raw);
        let text = match &mut delta {
            Some(Delta::Text { text }) => Some(("text", text)),
            Some(Delta::Thinking { thinking }) => Some(("thinking", thinking)),
            Some(Delta::InputJson { partial_json }) => Some(("partial_json", partial_json)),
            // Another kind, or the start or the end of a block.
            _ => {
                self.written.remove(&block);
                None
            }
        };
        if let Some((field, text)) = text {
            let written = self.written.entry(block).or_default();
            let before = written.len();
            written.push_str(text);
            let mut masked = std::mem::take(text).into_bytes();
            for range in mask.find_begun(written.as_bytes()) {
                for at in range.start.max(before)..range.end {
                    masked[at - before] = b'*';
                }
            }
            let plain = written[before..].to_owned();
            // Every byte of a value is replaced or none, so this is text still.
            *text = String::from_utf8_lossy(&masked).into_owned();
            if *text != plain {
                raw = with_piece(&raw, field, text);
            }
            let mut cut = written.len().saturating_sub(mask.longest());
            while !written.is_char_boundary(cut) {
                cut -= 1;
            }
            written.drain(..cut);
        }
        mask.apply_to(StructuredEvent::StreamDelta {
            event_type,
            index,
            delta,
            parent_tool_use_id,
            raw,
        })
    }
}

/// The line `raw` of a piece with `text` in the `field` of its delta. The piece may be a letter that
/// the rest of the line is full of, so nothing else is looked at. What is stored is the line.
fn with_piece(raw: &str, field: &str, text: &str) -> String {
    let mut line: serde_json::Value = serde_json::from_str(raw).unwrap_or_default();
    match line.pointer_mut(&format!("/event/delta/{field}")) {
        Some(piece) => *piece = text.into(),
        // The piece was read from this very place.
        None => return String::new(),
    }
    line.to_string()
}

/// `text` as a JSON string holds it, without the quotes.
#[cfg(test)]
fn inside_json(text: &str) -> String {
    let quoted = serde_json::Value::from(text).to_string();
    quoted[1..quoted.len() - 1].to_owned()
}

/// The values handed over, by who they were handed to (a session's directory on a daemon). A value
/// that was replaced or removed since stays until its holder is [`Self::keep`] no longer: text
/// written before the change still holds it.
#[derive(Debug)]
pub struct HandedSecrets<K> {
    by_holder: HashMap<K, SecretMask>,
}

impl<K> Default for HandedSecrets<K> {
    fn default() -> Self {
        Self {
            by_holder: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash> HandedSecrets<K> {
    /// `value` was handed to `holder`.
    pub fn remember(&mut self, holder: K, value: &SecretToken) {
        self.by_holder.entry(holder).or_default().add(value);
    }

    /// Forget what was handed to every holder that `listed` does not name.
    pub fn keep(&mut self, listed: impl Fn(&K) -> bool) {
        self.by_holder.retain(|holder, _| listed(holder));
    }

    /// Everything handed over, to whomever: a session that got hold of another's value is masked too.
    pub fn mask(&self) -> SecretMask {
        let mut all = SecretMask::default();
        for mask in self.by_holder.values() {
            for form in &mask.forms {
                all.add_form(form);
            }
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(values: &[&str]) -> SecretMask {
        let mut mask = SecretMask::default();
        for value in values {
            mask.add(&SecretToken::new(*value));
        }
        mask
    }

    #[test]
    fn a_value_is_overwritten_with_as_many_stars_and_nothing_else_changes() {
        let m = mask(&["ghp_abcdef"]);
        assert_eq!(
            m.apply("before ghp_abcdef after ghp_abcdef"),
            "before ********** after **********"
        );
        let text = "żółć ghp_abcdef żółć";
        assert_eq!(m.apply(text).len(), text.len());
        assert_eq!(m.find(b"xghp_abcdefy"), vec![1..11]);
        assert!(matches!(m.apply("nothing here"), Cow::Borrowed(_)));
    }

    fn written(pieces: &[&str]) -> String {
        let (m, mut events) = (mask(&["ghp_abcdefgh"]), EventMask::default());
        let mut all = String::new();
        for piece in pieces {
            let line = serde_json::json!({"type":"stream_event","event":{"type":
                "content_block_delta","index":0,"delta":{"type":"text_delta","text":piece}}});
            let event = crate::sessions::structured::parse_line(&line.to_string());
            let StructuredEvent::StreamDelta {
                delta: Some(Delta::Text { text }),
                raw,
                ..
            } = events.apply(&m, event)
            else {
                panic!("not a text delta");
            };
            assert!(raw.contains(&inside_json(&text)), "{raw} without {text}");
            all.push_str(&text);
        }
        all
    }

    #[test]
    fn a_value_in_pieces_is_masked_once_its_start_is_known() {
        assert_eq!(written(&["x ghp_abcdefgh y"]), "x ************ y");
        assert_eq!(written(&["x ghp_abcd", "ef", "gh y"]), "x ************ y");
        assert_eq!(written(&["x ghp_", "abcd", "efgh y"]), "x ghp_******** y");
        // What only began like one, a quote before it, and text that is no ASCII.
        assert_eq!(written(&["\"żó ghp_abcd", "żó"]), "\"żó ********żó");
        assert_eq!(written(&["ghp_ab", " and ghp_ab"]), "ghp_ab and ghp_ab");
    }

    /// A piece may be a letter that the line around it is full of, and what is stored is the line.
    #[test]
    fn a_line_whose_piece_is_masked_reads_back_as_the_same_event() {
        use crate::sessions::structured::{decode_events, encode_events, SequencedEvent};
        let (m, mut events) = (mask(&["type:index0"]), EventMask::default());
        let (mut masked, mut text) = (Vec::new(), String::new());
        for piece in "type:index0 e".chars().map(String::from) {
            for (kind, field) in [("text_delta", "text"), ("input_json_delta", "partial_json")] {
                let index = u64::from(field == "text");
                let line = serde_json::json!({"type":"stream_event","event":{"type":
                    "content_block_delta","index":index,"delta":{"type":kind,field:piece}},
                    "parent_tool_use_id":null,"session_id":"s","uuid":"type"});
                let event = crate::sessions::structured::parse_line(&line.to_string());
                masked.push(events.apply(&m, event));
            }
        }
        let numbered = |event: &StructuredEvent| SequencedEvent {
            seq: 0,
            event: event.clone(),
        };
        let saved: Vec<_> = masked.iter().map(numbered).collect();
        let (_, read) = decode_events(&encode_events(0, &saved)).unwrap();
        assert_eq!(read, masked);
        for event in &read {
            let StructuredEvent::StreamDelta { delta, .. } = event else {
                panic!("not a delta: {event:?}");
            };
            if let Some(Delta::Text { text: piece }) = delta {
                text.push_str(piece);
            }
        }
        assert_eq!(text, "type:in**** e");
    }

    #[test]
    fn a_value_a_terminal_broke_over_its_rows_is_masked_in_each() {
        let m = mask(&["ghp_abcdefgh"]);
        let rows = |rows: &[&str]| rows.iter().map(|r| (*r).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            m.apply_rows(rows(&[
                "it is ghp_",
                "abcd",
                "efgh now",
                "",
                "ghp_abcdefgh"
            ])),
            rows(&["it is ****", "****", "**** now", "", "************"])
        );
        assert_eq!(
            m.apply_rows(rows(&["ghp_", "other"])),
            rows(&["ghp_", "other"])
        );
    }

    #[test]
    fn overlapping_values_are_masked_whole_whatever_their_order() {
        for values in [
            ["ghp_token", "ghp_token_long"],
            ["ghp_token_long", "ghp_token"],
        ] {
            let m = mask(&values);
            assert_eq!(m.apply("[ghp_token_long]"), "[**************]");
            assert_eq!(m.apply("[ghp_token]"), "[*********]");
        }
        // The end of one is the start of the other, and a value overlaps itself.
        assert_eq!(
            mask(&["aaaabbbb", "bbbbcccc"]).apply("-aaaabbbbcccc-"),
            "-************-"
        );
        assert_eq!(mask(&["abababab"]).apply("-ababababab-"), "-**********-");
    }

    #[test]
    fn values_of_the_same_length_are_each_masked() {
        let m = mask(&["ghp_first1", "ghp_second"]);
        assert_eq!(
            m.apply("ghp_second ghp_first1 ghp_third1"),
            "********** ********** ghp_third1"
        );
    }

    #[test]
    fn a_short_value_is_left_alone() {
        let m = mask(&["", "a", "1234567"]);
        assert!(m.is_empty());
        assert_eq!(m.apply("a 1234567"), "a 1234567");
        assert!(!mask(&["12345678"]).is_empty());
    }

    #[test]
    fn a_json_line_stays_json_also_for_a_value_json_escapes() {
        let value = "se\"cret\\value";
        let line = serde_json::json!({"out": format!("token {value}!"), "n": 1}).to_string();
        let m = mask(&[value]);
        let masked = m.apply(&line);
        assert_eq!(masked.len(), line.len());
        let read: serde_json::Value = serde_json::from_str(&masked).unwrap();
        assert_eq!(
            read["out"],
            format!("token {}!", "*".repeat(value.len() + 2))
        );
        assert_eq!(read["n"], 1);
    }

    #[test]
    fn a_typed_value_is_masked_in_every_string_of_it() {
        let m = mask(&["ghp_abcdef"]);
        let value = vec![("x ghp_abcdef".to_owned(), 7_u32), ("y".to_owned(), 8)];
        assert_eq!(
            m.apply_to(value),
            vec![("x **********".to_owned(), 7), ("y".to_owned(), 8)]
        );
    }

    #[test]
    fn a_replaced_value_is_kept_while_its_session_is_listed() {
        let mut handed = HandedSecrets::default();
        handed.remember("a", &SecretToken::new("ghp_old_one"));
        handed.remember("a", &SecretToken::new("ghp_new_one"));
        handed.remember("b", &SecretToken::new("ghp_other_b"));
        let text = "ghp_old_one ghp_new_one ghp_other_b";
        assert_eq!(
            handed.mask().apply(text),
            "*********** *********** ***********"
        );
        handed.keep(|holder| *holder == "a");
        assert_eq!(
            handed.mask().apply(text),
            "*********** *********** ghp_other_b"
        );
        handed.keep(|_| false);
        assert!(handed.mask().is_empty());
    }

    #[test]
    fn no_value_shows_in_debug() {
        let mut handed = HandedSecrets::default();
        handed.remember("a", &SecretToken::new("ghp_abcdef"));
        assert!(!handed.mask().is_empty());
        assert!(!format!("{handed:?} {:?}", handed.mask()).contains("ghp_"));
    }
}
