//! The difference between two texts that are in no repository (#2996 FR-007): a start-up script in
//! force and the proposed one, as the client shows any other diff. Pure.

use crate::platform::client_api::messages::{DiffLine, DiffLineKind, FileDiff, Hunk};

/// Unchanged lines shown before and after a change.
const CONTEXT: usize = 3;
/// The most pairs of lines that are compared; past it all that differs is one replacement.
const MAX_PAIRS: usize = 4_000_000;

/// The unified diff from `old` to `new`; a text that is not there is empty.
#[must_use]
pub fn text_diff(old: &str, new: &str) -> FileDiff {
    let lines = numbered(&lines_of(old), &lines_of(new));
    let changed = |line: &DiffLine| line.kind != DiffLineKind::Context;
    let mut hunks: Vec<Hunk> = Vec::new();
    let mut at = 0;
    while let Some(first) = lines[at..].iter().position(changed) {
        let first = at + first;
        // The hunk ends before a run of unchanged lines that is long enough to part two hunks.
        let mut last = first;
        while let Some(gap) = lines[last + 1..].iter().position(changed) {
            if gap > 2 * CONTEXT {
                break;
            }
            last += gap + 1;
        }
        let from = first.saturating_sub(CONTEXT).max(at);
        let to = (last + 1 + CONTEXT).min(lines.len());
        hunks.push(hunk(&lines[from..to], &lines[..from]));
        at = last + 1;
    }
    let no_newline = |text: &str| !text.is_empty() && !text.ends_with('\n');
    if let Some(end) = hunks.last_mut() {
        let has = |side: fn(&DiffLine) -> Option<u32>, text: &str| {
            let count = u32::try_from(text.lines().count()).unwrap_or(u32::MAX);
            no_newline(text) && end.lines.iter().any(|line| side(line) == Some(count))
        };
        let (old, new) = (has(|line| line.old, old), has(|line| line.new, new));
        (end.old_no_newline, end.new_no_newline) = (old, new);
    }
    FileDiff::Text { hunks }
}

/// The lines of `text` with their endings, so that only the last newline makes two texts differ.
fn lines_of(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// Every line of both, in order, with its numbers.
fn numbered(old: &[&str], new: &[&str]) -> Vec<DiffLine> {
    let head = common(old.iter().zip(new));
    let (old_rest, new_rest) = (&old[head..], &new[head..]);
    let tail = common(old_rest.iter().rev().zip(new_rest.iter().rev()));
    let old_mid = &old_rest[..old_rest.len() - tail];
    let new_mid = &new_rest[..new_rest.len() - tail];

    let mut all = Numbered::default();
    for line in &old[..head] {
        all.push(DiffLineKind::Context, line);
    }
    let kept = kept(old_mid, new_mid);
    let (mut o, mut n) = (0, 0);
    let ends = std::iter::once((old_mid.len(), new_mid.len()));
    for (old_at, new_at) in kept.into_iter().chain(ends) {
        for line in &old_mid[o..old_at] {
            all.push(DiffLineKind::Removed, line);
        }
        for line in &new_mid[n..new_at] {
            all.push(DiffLineKind::Added, line);
        }
        if let Some(line) = old_mid.get(old_at) {
            all.push(DiffLineKind::Context, line);
        }
        (o, n) = (old_at + 1, new_at + 1);
    }
    for line in &old[old.len() - tail..] {
        all.push(DiffLineKind::Context, line);
    }
    all.lines
}

fn common<'a>(pairs: impl Iterator<Item = (&'a &'a str, &'a &'a str)>) -> usize {
    pairs.take_while(|(old, new)| old == new).count()
}

/// The pairs of lines that both have, in order: a longest common subsequence.
fn kept(old: &[&str], new: &[&str]) -> Vec<(usize, usize)> {
    if old.len().saturating_mul(new.len()) > MAX_PAIRS {
        return Vec::new();
    }
    let width = new.len() + 1;
    let mut longest = vec![0u32; (old.len() + 1) * width];
    for o in (0..old.len()).rev() {
        for n in (0..new.len()).rev() {
            longest[o * width + n] = if old[o] == new[n] {
                longest[(o + 1) * width + n + 1] + 1
            } else {
                longest[(o + 1) * width + n].max(longest[o * width + n + 1])
            };
        }
    }
    let (mut o, mut n, mut pairs) = (0, 0, Vec::new());
    while o < old.len() && n < new.len() {
        if old[o] == new[n] {
            pairs.push((o, n));
            (o, n) = (o + 1, n + 1);
        } else if longest[(o + 1) * width + n] >= longest[o * width + n + 1] {
            o += 1;
        } else {
            n += 1;
        }
    }
    pairs
}

#[derive(Default)]
struct Numbered {
    lines: Vec<DiffLine>,
    old: u32,
    new: u32,
}

impl Numbered {
    fn push(&mut self, kind: DiffLineKind, line: &str) {
        let next = |count: &mut u32| {
            *count += 1;
            Some(*count)
        };
        let old = (kind != DiffLineKind::Added).then(|| next(&mut self.old));
        let new = (kind != DiffLineKind::Removed).then(|| next(&mut self.new));
        self.lines.push(DiffLine {
            kind,
            old: old.flatten(),
            new: new.flatten(),
            text: line.strip_suffix('\n').unwrap_or(line).to_owned(),
        });
    }
}

/// The hunk of `lines`, which stand after `before`.
fn hunk(lines: &[DiffLine], before: &[DiffLine]) -> Hunk {
    let side = |of: fn(&DiffLine) -> Option<u32>| {
        let count = |lines: &[DiffLine]| lines.iter().filter(|line| of(line).is_some()).count();
        let (start, len) = (count(before), count(lines));
        // As git has it: a side without lines names the line before it.
        let start = if len == 0 { start } else { start + 1 };
        let small = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        (small(start), small(len))
    };
    let ((old_start, old_len), (new_start, new_len)) = (side(|l| l.old), side(|l| l.new));
    Hunk {
        old_start,
        old_len,
        new_start,
        new_len,
        section: String::new(),
        lines: lines.to_vec(),
        old_no_newline: false,
        new_no_newline: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hunks(old: &str, new: &str) -> Vec<Hunk> {
        match text_diff(old, new) {
            FileDiff::Text { hunks } => hunks,
            other => panic!("{other:?}"),
        }
    }

    fn shown(hunk: &Hunk) -> String {
        let Hunk {
            old_start,
            old_len,
            new_start,
            new_len,
            ..
        } = hunk;
        let mut text = format!("{old_start},{old_len} {new_start},{new_len}");
        for line in &hunk.lines {
            let sign = match line.kind {
                DiffLineKind::Context => ' ',
                DiffLineKind::Added => '+',
                DiffLineKind::Removed => '-',
            };
            text.push_str(&format!("|{sign}{}", line.text));
        }
        text
    }

    fn lines(range: std::ops::RangeInclusive<u32>) -> String {
        range.map(|n| format!("{n}\n")).collect()
    }

    #[test]
    fn a_new_text_is_all_added_and_a_removed_one_all_removed() {
        let new = hunks("", "a\nb\n");
        assert_eq!(new.iter().map(shown).collect::<Vec<_>>(), ["0,0 1,2|+a|+b"]);
        let gone = hunks("a\nb\n", "");
        assert_eq!(
            gone.iter().map(shown).collect::<Vec<_>>(),
            ["1,2 0,0|-a|-b"]
        );
        assert_eq!(hunks("a\n", "a\n"), []);
    }

    #[test]
    fn a_change_has_three_lines_around_it_and_far_ones_are_apart() {
        let old = lines(1..=20);
        let near = old.replace("5\n", "five\n");
        let near = near.replace("1five\n", "15\n");
        let both = near.replace("\n18\n", "\n18\nmore\n");
        assert_eq!(
            hunks(&old, &both).iter().map(shown).collect::<Vec<_>>(),
            [
                "2,7 2,7| 2| 3| 4|-5|+five| 6| 7| 8",
                "16,5 16,6| 16| 17| 18|+more| 19| 20"
            ]
        );
        let close = old.replace("\n5\n", "\n").replace("\n12\n", "\n");
        assert_eq!(hunks(&old, &close).len(), 1, "six lines between them");
    }

    #[test]
    fn lines_in_between_are_kept_and_numbered_on_both_sides() {
        let all = hunks("a\nb\nc\nd\n", "a\nx\nc\ny\nd\n");
        assert_eq!(shown(&all[0]), "1,4 1,5| a|-b|+x| c|+y| d");
        let last = all[0].lines.last().unwrap();
        assert_eq!((last.old, last.new), (Some(4), Some(5)));
    }

    #[test]
    fn a_missing_last_newline_is_told_on_its_side() {
        let all = hunks("a\nb", "a\nb\n");
        assert_eq!(shown(&all[0]), "1,2 1,2| a|-b|+b");
        assert!(all[0].old_no_newline && !all[0].new_no_newline);
        let far = format!("x\n{}", lines(1..=9));
        let all = hunks(far.trim_end(), far.replace('x', "y").trim_end());
        assert!(!all[0].old_no_newline, "the last line is not shown");
    }

    #[test]
    fn two_texts_with_too_many_lines_are_one_replacement() {
        let (old, new) = (lines(1..=3000), lines(1..=3001).replace('1', "x"));
        let all = hunks(&format!("same\n{old}"), &format!("same\n{new}"));
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].old_len, all[0].new_len), (3001, 3002));
    }
}
