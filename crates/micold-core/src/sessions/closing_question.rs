//! The question with which a turn's closing text ends (#2901).
//!
//! A CLI reports the last text of a turn. This finds the question that ends it, so that whoever
//! drives the session can be told what it asks. It reads just enough markdown to know paragraphs,
//! lists and code apart; it does not judge what a question means.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// The most characters of a question text, the marks of a cut included.
pub const QUESTION_LIMIT: usize = 2_000;

/// What stands where a question text was cut.
const CUT: &str = "[…]";

/// The question with which `text` ends: the paragraph or list that holds it, with all that follows,
/// in at most [`QUESTION_LIMIT`] characters. `None` when `text` does not end with a question.
///
/// What counts is the last paragraph, or the last item of a list and the paragraph directly before
/// the list. Code blocks at the end are left out for that.
pub fn closing_question(text: &str) -> Option<String> {
    let mut blocks = blocks(text);
    while blocks.last().is_some_and(|b| b.kind == Kind::Code) {
        blocks.pop();
    }
    let last = blocks.pop()?;
    let before = match last.kind {
        Kind::List => blocks.pop().filter(|b| b.kind == Kind::Paragraph),
        _ => None,
    };
    let asked_before = before.as_ref().and_then(|b| last_mark(text, b));
    let asked_last = last_mark(text, &last);
    let end = asked_last.or(asked_before)?;
    let start = match before {
        Some(before) if asked_before.is_some() => before.start,
        _ => last.start,
    };
    Some(shortened(text[start..].trim_end(), end - start))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Paragraph,
    List,
    Code,
}

struct Block {
    kind: Kind,
    /// Where its first line starts, in bytes.
    start: usize,
    /// Its runs of text without a blank line, a new item or code between; of a list, those of its
    /// last item only.
    runs: Vec<Range<usize>>,
}

/// The list that the next line may continue.
struct OpenList {
    /// The indent of its first marker.
    base: usize,
    /// Where the text of the current item and of the items around it begins, outermost first.
    contents: Vec<usize>,
}

struct Fence {
    mark: char,
    len: usize,
    indent: usize,
}

fn blocks(text: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut list: Option<OpenList> = None;
    let mut fence: Option<Fence> = None;
    // Whether the line before was text that this line may go on with, and whether it was blank.
    let (mut in_text, mut after_blank) = (false, false);
    let mut end = 0;
    for line in text.split_inclusive('\n') {
        let start = end;
        end += line.len();
        let (indent, line) = indented(line);
        if let Some(open) = &fence {
            if open.closed_by(indent, line) {
                fence = None;
            }
            continue;
        }
        let was_blank = std::mem::replace(&mut after_blank, line.is_empty());
        if line.is_empty() {
            in_text = false;
            continue;
        }

        if let Some(open) = &mut list {
            while open.contents.len() > 1 && open.contents.last().is_some_and(|c| indent < *c) {
                open.contents.pop();
            }
            let inside = indent > open.base;
            let item = blocks.last_mut().expect("an open list is the last block");
            if !in_text && open.contents.last().is_some_and(|c| indent >= c + 4) {
                continue;
            }
            if is_break(line) || is_heading(line) {
                in_text = false;
                if inside {
                    item.runs.push(start..end);
                    continue;
                }
            } else if let Some(content) = marker(line) {
                if !inside {
                    item.runs.clear();
                    open.contents.clear();
                }
                open.contents.push(indent + content);
                fence = Fence::opened_by(indent, line[content..].trim_start());
                in_text = fence.is_none();
                if in_text {
                    item.runs.push(start..end);
                }
                continue;
            } else if inside || !was_blank {
                fence = Fence::opened_by(indent, line);
                match item.runs.last_mut() {
                    _ if fence.is_some() => {}
                    Some(run) if in_text => run.end = end,
                    _ => item.runs.push(start..end),
                }
                in_text = fence.is_none();
                continue;
            }
            list = None;
        }

        let (kind, goes_on) = if !in_text && indent >= 4 {
            (Kind::Code, false)
        } else if is_break(line) {
            in_text = false;
            continue;
        } else if is_heading(line) {
            in_text = false;
            (Kind::Paragraph, false)
        } else if let Some(content) = marker(line) {
            list = Some(OpenList {
                base: indent,
                contents: vec![indent + content],
            });
            fence = Fence::opened_by(indent, line[content..].trim_start());
            in_text = false;
            (Kind::List, fence.is_none())
        } else {
            fence = Fence::opened_by(indent, line);
            match fence {
                Some(_) => (Kind::Code, false),
                None => (Kind::Paragraph, true),
            }
        };
        if in_text && goes_on {
            if let Some(run) = blocks.last_mut().and_then(|b| b.runs.last_mut()) {
                run.end = end;
            }
        } else {
            let whole = start..end;
            let is_text = kind != Kind::Code && fence.is_none();
            blocks.push(Block {
                kind,
                start,
                runs: is_text.then_some(whole).into_iter().collect(),
            });
        }
        in_text = goes_on;
    }
    blocks
}

/// The columns by which `line` is indented, and the rest of it without the line end.
fn indented(line: &str) -> (usize, &str) {
    let rest = line.trim_start_matches([' ', '\t']);
    let columns = line[..line.len() - rest.len()].chars().fold(0, |at, c| {
        if c == '\t' {
            at / 4 * 4 + 4
        } else {
            at + 1
        }
    });
    (columns, rest.trim_end())
}

/// Whether `line` is a thematic break, such as `---` or `* * *`.
fn is_break(line: &str) -> bool {
    let Some(mark) = line.chars().next().filter(|c| "-*_".contains(*c)) else {
        return false;
    };
    line.matches(mark).count() >= 3 && line.chars().all(|c| c == mark || c.is_whitespace())
}

fn is_heading(line: &str) -> bool {
    let rest = line.trim_start_matches('#');
    (1..=6).contains(&(line.len() - rest.len())) && (rest.is_empty() || rest.starts_with(' '))
}

/// Where the text of the list item begins that `line` starts, in bytes, or `None` when it starts
/// none.
fn marker(line: &str) -> Option<usize> {
    let name = line.split([' ', '\t']).next()?;
    let ordered = name.strip_suffix(['.', ')']).is_some_and(|n| {
        let number = !n.is_empty() && n.len() <= 9 && n.bytes().all(|b| b.is_ascii_digit());
        number || (n.len() == 1 && n.as_bytes()[0].is_ascii_alphabetic())
    });
    if !ordered && !["-", "*", "+"].contains(&name) {
        return None;
    }
    let rest = &line[name.len()..];
    let gap = rest.len() - rest.trim_start().len();
    // More than four spaces are one, and then indented code.
    (gap > 0).then_some(name.len() + if gap > 4 { 1 } else { gap })
}

impl Fence {
    fn opened_by(indent: usize, line: &str) -> Option<Self> {
        let mark = line.chars().next().filter(|c| "`~".contains(*c))?;
        let info = line.trim_start_matches(mark);
        let len = line.len() - info.len();
        // Backticks after the opening ones make it inline code.
        (len >= 3 && !(mark == '`' && info.contains('`'))).then_some(Self { mark, len, indent })
    }

    fn closed_by(&self, indent: usize, line: &str) -> bool {
        indent < self.indent + 4
            && line.len() >= self.len
            && line.trim_start_matches(self.mark).is_empty()
    }
}

/// The end of the last question mark in `block` that ends a sentence, in bytes of `text`.
fn last_mark(text: &str, block: &Block) -> Option<usize> {
    block.runs.iter().rev().find_map(|run| {
        let prose = without_code(&text[run.clone()]);
        let mut marks = prose.rmatch_indices(['?', '？', '؟']);
        marks.find_map(|(at, mark)| {
            let end = at + mark.len();
            let next = prose[end..]
                .trim_start_matches(closes_after_a_mark)
                .chars()
                .next();
            (mark == "？" || next.is_none_or(char::is_whitespace)).then_some(run.start + end)
        })
    })
}

/// Emphasis, a closing quote (`“` and `‘` close in German) or a closing bracket.
fn closes_after_a_mark(c: char) -> bool {
    "*_~\"'”’“‘»›«‹」』)]}）］｝】》〉".contains(c)
}

/// `run` with each inline code replaced by as many bytes of a letter, so that every position stays.
fn without_code(run: &str) -> String {
    let mut ticks: Vec<Range<usize>> = Vec::new();
    for (at, _) in run.match_indices('`') {
        match ticks.last_mut() {
            Some(last) if last.end == at => last.end += 1,
            _ => ticks.push(at..at + 1),
        }
    }
    let mut prose = run.to_string();
    let mut next = 0;
    while let Some(open) = ticks.get(next) {
        next += 1;
        let close = ticks[next..].iter().position(|t| t.len() == open.len());
        if let Some(close) = close {
            let code = open.start..ticks[next + close].end;
            prose.replace_range(code.clone(), &"x".repeat(code.len()));
            next += close + 1;
        }
    }
    prose
}

/// `text` in at most [`QUESTION_LIMIT`] characters, with [`CUT`] where something is left out. What
/// ends at the byte `asked`, the last question mark, is always kept to its end.
fn shortened(text: &str, asked: usize) -> String {
    let len = text.chars().count();
    if len <= QUESTION_LIMIT {
        return text.to_string();
    }
    let asked = text[..asked].chars().count();
    let one_cut = QUESTION_LIMIT - CUT.chars().count();
    let two_cuts = one_cut - CUT.chars().count();
    // In characters. A cut moves inwards to a grapheme's edge, but never past the question mark.
    let mut edges = vec![0];
    for grapheme in text.graphemes(true) {
        edges.push(edges[edges.len() - 1] + grapheme.chars().count());
    }
    let end_at = |most: usize| edges[edges.partition_point(|e| *e <= most) - 1].max(asked);
    let start_at = |least: usize| edges[edges.partition_point(|e| *e < least)].min(asked - 1);

    let (start, end) = if asked <= one_cut {
        (0, end_at(one_cut))
    } else if len - asked <= one_cut / 2 {
        (start_at(len - one_cut), len)
    } else {
        let end = end_at(asked + two_cuts / 2);
        (start_at(end - two_cuts), end)
    };
    let kept = text.chars().skip(start).take(end - start);
    let mut cut = String::new();
    cut.push_str(if start > 0 { CUT } else { "" });
    cut.extend(kept);
    cut.push_str(if end < len { CUT } else { "" });
    cut
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` ends with a question, and all of it is the question text.
    #[track_caller]
    fn whole(text: &str) {
        assert_eq!(closing_question(text).as_deref(), Some(text));
    }

    #[track_caller]
    fn none(text: &str) {
        assert_eq!(closing_question(text), None, "{text:?}");
    }

    #[test]
    fn a_last_paragraph_with_a_question_is_one() {
        for text in [
            "Should I also migrate the old records?",
            "Should I merge? I recommend yes.",
            "Should I merge?\nI recommend yes.",
            "Should I\nmerge\nit?",
            "Which one?\nAnd when?",
            "Really??",
            "## Shall I go on?",
            "> Shall I go on?",
        ] {
            whole(text);
        }
    }

    #[test]
    fn marks_quotes_and_brackets_after_the_question_mark_do_not_hide_it() {
        for text in [
            "**Proceed?**",
            "_Proceed?_ I would.",
            "~~Proceed?~~",
            "(Shall I proceed?)",
            "[Shall I proceed?]",
            "The user asked \"proceed?\"",
            "The user asked “proceed?”",
            "The user asked 'proceed?'",
            "Il demande « on y va ?»",
            "**(\"Proceed?\")**",
        ] {
            whole(text);
        }
    }

    #[test]
    fn the_question_marks_of_other_scripts_count() {
        whole("続けますか？");
        whole("続けますか？はい。");
        whole("هل أتابع؟");
        none("هل؟أتابع");
    }

    #[test]
    fn a_text_that_ends_without_a_question_has_none() {
        for text in [
            "",
            "  \n\n",
            "All done.",
            "Should I merge?\n\nLet me know.",
            "Why?\n\n## Result\n\nIt works.",
            "Tell me whether to merge",
            "Really?! No.",
        ] {
            none(text);
        }
    }

    #[test]
    fn a_question_mark_in_a_word_or_in_code_does_not_count() {
        for text in [
            "It is at /list?page=2 now.",
            "I call `foo()?` there.",
            "I call ``a ` b? `` there.",
            "I call `foo()? ` and `bar? `.",
            "It is a?`b` now.",
            "Run this:\n\n```\nwho goes?\n```",
            "Run this:\n\n~~~sh\nwho goes?\n~~~",
            "Run this:\n\n    who goes?",
            "Run this:\n\n````\n```\nwho goes?\n```\n````",
            "Run this:\n\n```\nwho goes?",
            "```\nwho goes?\n```",
        ] {
            none(text);
        }
        whole("Is `foo()` right?");
        whole("Is a lone ` right?");
        whole("Is a lone ` or two `` right?");
    }

    #[test]
    fn a_list_counts_by_its_last_item_or_the_paragraph_before_it() {
        for text in [
            "Which store?\n\n1. Redis\n2. Postgres",
            "Which store?\n- Redis\n- Postgres",
            "Which store?\n\na) Redis\n\nb) Postgres",
            "Which store?\n\n* Redis\n  with a disk\n\n  and a copy\n* Postgres\nas now",
            "- Redis is up.\n- Shall I use it?",
            "+ Redis is up.\n+ Which way?\n  - now\n  - later",
            "1. Redis is up.\n\n2. Shall I use it?\n\n   It is free.",
            "**Which store?**\n\n---\n\n- Redis\n- Postgres",
        ] {
            whole(text);
        }
        for text in [
            "- Shall I use Redis?\n- Postgres is up.",
            "Which store?\n\nThere are two.\n\n- Redis\n- Postgres",
            "Two are up.\n\n- Shall I use it?\n- Postgres\n  - with a disk",
            "Which store?\n\n- Redis\n- Postgres\n\nLet me know.",
            "Two are up:\n- Redis\n- run this:\n\n  ```\n  who goes?\n  ```",
            "Two are up:\n- Redis\n- run this:\n\n      who goes?",
        ] {
            none(text);
        }
        // Inline code ends with its item, so these backticks are no pair.
        whole("- Redis has a `\n  - who? or `");
    }

    #[test]
    fn a_code_block_at_the_end_is_left_out() {
        for text in [
            "Shall I run this?\n\n```sh\nrm -r target\n```",
            "Shall I run this?\n```sh\nrm -r target\n```",
            "Shall I run this?\n\n    rm -r target\n\n    sync",
            "Shall I run these?\n\n```\na\n```\n\n~~~\nb\n~~~",
            "Which one?\n\n- a\n- b\n\n```\na && b\n```",
            "Which one?\n\n- a\n- b\n```\na && b\n```",
            "- This is a.\n- Shall I run it?\n\n```\na\n```",
        ] {
            whole(text);
        }
        none("Shall I?\n\nIt runs this.\n\n```\na\n```");
        none("Shall I?\n\n```\na\n```\n\n- b\n- c");
    }

    #[test]
    fn the_text_starts_where_the_question_does_and_runs_to_the_end() {
        for (before, question) in [
            ("I am done.\n\n", "Shall I merge? I would."),
            ("I am done.\n", "- It is green.\n- Shall I merge?"),
            (
                "I am done.\n\n",
                "Which way?\n\n- now\n- later\n\n```\na\n```",
            ),
            ("```\na\n```\n", "Shall I merge?"),
            ("# Result\n", "Shall I merge?"),
            ("I am done.\n\n---\n", "Shall I merge?"),
            ("I am done.\r\n\r\n", "Shall I merge?\r\nI would."),
        ] {
            let text = format!("{before}{question}\n\n");
            assert_eq!(closing_question(&text).as_deref(), Some(question));
        }
    }

    /// A question of `before` characters up to its mark, and `after` more behind it.
    fn long(before: usize, after: usize) -> String {
        format!("{}?{}", "b".repeat(before - 1), " a".repeat(after / 2))
    }

    #[test]
    fn two_thousand_characters_stay_whole_and_one_more_is_cut() {
        let asked = |n: usize| "é".repeat(n - 1) + "?";
        whole(&asked(QUESTION_LIMIT));
        whole(&long(100, QUESTION_LIMIT - 100));
        let cut = closing_question(&asked(QUESTION_LIMIT + 1)).unwrap();
        assert_eq!(cut.chars().count(), QUESTION_LIMIT);
        assert_eq!(cut, format!("{CUT}{}?", "é".repeat(QUESTION_LIMIT - 4)));
    }

    #[test]
    fn a_cut_keeps_the_last_question_up_to_its_mark() {
        // Long after it: only the end is cut.
        let text = long(1_997, 5_000);
        let cut = closing_question(&text).unwrap();
        assert_eq!(cut, format!("{}{CUT}", &text[..1_997]));
        // Long before it, little after it: only the start is cut.
        let text = long(5_000, 100);
        let cut = closing_question(&text).unwrap();
        assert_eq!(cut, format!("{CUT}{}", &text[text.len() - 1_997..]));
        // Long before and after it: each side has half.
        let text = long(5_000, 5_000);
        let cut = closing_question(&text).unwrap();
        assert_eq!(cut, format!("{CUT}{}{CUT}", &text[5_000 - 997..5_997]));
        // The last of several.
        let text = format!("{}{}", "Why? ".repeat(1_000), "And when?");
        let cut = closing_question(&text).unwrap();
        assert!(cut.starts_with(CUT) && cut.ends_with("Why? And when?"));
        assert_eq!(cut.chars().count(), QUESTION_LIMIT);
        // An earlier item's question is no question of the text, so the cut may lose it.
        let choices = "- Why not?\n".repeat(400);
        let cut = closing_question(&format!("Which way?\n\n{choices}- c")).unwrap();
        assert!(cut.starts_with("Which way?\n\n- Why") && cut.ends_with(CUT));
    }

    #[test]
    fn a_cut_splits_no_grapheme() {
        const FAMILY: &str = "👩‍👩‍👧‍👦";
        let families = |n: usize| FAMILY.repeat(n);
        for text in [
            format!("Which? {}", families(1_000)),
            format!("{}?", families(1_000)),
            format!("{}? {}", families(1_000), families(1_000)),
        ] {
            let cut = closing_question(&text).unwrap();
            assert!(cut.chars().count() <= QUESTION_LIMIT);
            assert!(cut.chars().count() > QUESTION_LIMIT - 2 * FAMILY.chars().count());
            let kept = cut
                .replace(CUT, "")
                .replace("Which", "")
                .replace(['?', ' '], "");
            assert_eq!(kept.replace(FAMILY, ""), "", "a family was split");
            assert!(cut.contains('?'));
        }
        // Not even when the mark itself carries what is over the limit.
        let text = format!("Which？{}", "\u{301}".repeat(3_000));
        assert!(closing_question(&text).unwrap().starts_with("Which？"));
        let text = format!("{}？{}", "b".repeat(3_000), "\u{301}".repeat(3_000));
        assert!(closing_question(&text).unwrap().contains("b？"));
    }
}
