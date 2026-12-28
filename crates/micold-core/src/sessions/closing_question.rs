//! The question with which a turn's closing text ends (#2901).

/// The most characters of a question text, the marks of a cut included.
pub const QUESTION_LIMIT: usize = 2_000;

/// What stands where a question text was cut.
const CUT: &str = "[…]";

/// The question with which `text` ends.
pub fn closing_question(_text: &str) -> Option<String> {
    None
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
            ("I am done.\n\n", "Which way?\n\n- now\n- later\n\n```\na\n```"),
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
            let kept = cut.replace(CUT, "").replace("Which", "").replace(['?', ' '], "");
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
