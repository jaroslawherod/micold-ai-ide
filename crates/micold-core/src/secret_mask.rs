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

use crate::scoped_credential::SecretToken;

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
