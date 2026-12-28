//! Sizes of texts in tokens, before the fitting to the reported figures (contracts/analysis.md §2,
//! §8).
//!
//! The figures are those of context-scope (<https://github.com/open-mercato/context-scope>),
//! MIT License, Copyright (c) 2026 Patryk Lewczuk (context-scope):
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy of this software
//! and associated documentation files (the "Software"), to deal in the Software without
//! restriction, including without limitation the rights to use, copy, modify, merge, publish,
//! distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
//! Software is furnished to do so, subject to the following conditions: the above copyright
//! notice and this permission notice shall be included in all copies or substantial portions of
//! the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
//! PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE
//! LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY ARISING FROM THE SOFTWARE OR ITS USE.

use super::{Step, StepBlock, StepKind};

/// Hundredths of a byte per token of prose and of code.
const PROSE_BYTES_PER_TOKEN_X100: u64 = 226;
const CODE_BYTES_PER_TOKEN_X100: u64 = 212;
/// What a message or a tool result costs beside its text.
const ENVELOPE: u64 = 30;
const IMAGE: u64 = 1_500;
/// A loaded tool whose size the launch did not note.
const REFERENCE: u64 = 400;
/// A text is code when over this share of its first characters are of `CODE_CHARS`.
const CODE_PERCENT: usize = 3;
const CODE_SAMPLE: usize = 4_000;
const CODE_CHARS: &str = "{}();=<>[]/\\|";

/// Whether a text is sized as code.
pub fn is_code(text: &str) -> bool {
    if text.starts_with(['{', '[']) {
        return true;
    }
    let (mut all, mut code) = (0, 0);
    for c in text.chars().take(CODE_SAMPLE) {
        all += 1;
        code += usize::from(CODE_CHARS.contains(c));
    }
    code * 100 > all * CODE_PERCENT
}

/// The estimate of `bytes` of prose or code, without an envelope.
pub fn tokens_of(bytes: u64, code: bool) -> u64 {
    let per_token = if code {
        CODE_BYTES_PER_TOKEN_X100
    } else {
        PROSE_BYTES_PER_TOKEN_X100
    };
    (bytes * 100).div_ceil(per_token)
}

/// The estimate of a block, which follows from its sizes alone.
pub fn estimate(block: &StepBlock) -> u64 {
    let text = || tokens_of(block.bytes, block.code);
    match block.kind {
        StepKind::Text => text(),
        StepKind::Message | StepKind::Result => text() + ENVELOPE,
        StepKind::Image => IMAGE,
        StepKind::Answer => block.tokens.unwrap_or(0),
        StepKind::Reference => block.tokens.unwrap_or_else(|| match block.bytes {
            0 => REFERENCE,
            _ => text(),
        }),
    }
}

/// Over the steps after a boundary that grew, the median of how far the sum of the estimates is
/// from the reported growth, in thousandths of it, rounded down.
pub fn median_difference(steps: &[Step]) -> Option<u64> {
    // Ratios in billionths, so that rounding to thousandths happens once, at the end.
    const SCALE: u128 = 1_000_000_000;
    let mut ratios: Vec<u128> = steps
        .iter()
        .filter(|s| !s.boundary && s.room > 0 && !s.blocks.is_empty())
        .map(|s| {
            let sum: u64 = s.blocks.iter().map(estimate).sum();
            let room = s.room.unsigned_abs();
            u128::from(sum.abs_diff(room)) * SCALE / u128::from(room)
        })
        .collect();
    if ratios.is_empty() {
        return None;
    }
    ratios.sort_unstable();
    let middle = ratios.len() / 2;
    let median = match ratios.len() % 2 {
        0 => (ratios[middle - 1] + ratios[middle]) / 2,
        _ => ratios[middle],
    };
    Some((median / (SCALE / 1_000)) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(kind: StepKind, bytes: u64, code: bool, tokens: Option<u64>) -> StepBlock {
        StepBlock {
            kind,
            bytes,
            code,
            tokens,
        }
    }

    fn step(boundary: bool, room: i64, blocks: Vec<StepBlock>) -> Step {
        Step {
            context: 0,
            boundary,
            room,
            blocks,
        }
    }

    #[test]
    fn prose_and_code_are_divided_by_their_figures() {
        // contracts/analysis.md §3: a system prompt of 3,155 bytes.
        assert_eq!(tokens_of(3_155, false), 1_397);
        assert_eq!(tokens_of(226, false), 100);
        assert_eq!(tokens_of(227, false), 101);
        assert_eq!(tokens_of(212, true), 100);
        assert_eq!(tokens_of(213, true), 101);
        assert_eq!(tokens_of(0, false), 0);
    }

    #[test]
    fn a_message_and_a_result_cost_their_envelope_and_an_image_a_fixed_figure() {
        let text = |kind| estimate(&block(kind, 5_356, false, None));
        assert_eq!(text(StepKind::Text), 2_370);
        assert_eq!(text(StepKind::Message), 2_400);
        assert_eq!(text(StepKind::Result), 2_400);
        assert_eq!(
            estimate(&block(StepKind::Image, 90_000, false, None)),
            1_500
        );
        assert_eq!(estimate(&block(StepKind::Answer, 9, false, Some(300))), 300);
        assert_eq!(estimate(&block(StepKind::Reference, 0, true, Some(77))), 77);
        assert_eq!(estimate(&block(StepKind::Reference, 212, true, None)), 100);
        assert_eq!(estimate(&block(StepKind::Reference, 0, true, None)), 400);
    }

    #[test]
    fn a_text_is_code_when_it_starts_as_json_or_over_three_percent_are_code_characters() {
        assert!(is_code("{\"a\": 1}"));
        assert!(is_code("[1, 2]"));
        assert!(!is_code(""));
        // 100 characters: 3 are not over 3%, 4 are.
        assert!(!is_code(&format!("{}();", "a".repeat(97))));
        assert!(is_code(&format!("{}();=", "a".repeat(96))));
        // Only the first 4,000 characters count: 120 of them are 3%.
        let late = "(".repeat(100);
        assert!(!is_code(&format!("{}{late}{late}", "ą".repeat(3_880))));
        assert!(is_code(&format!(
            "{}{}",
            "(".repeat(121),
            "a".repeat(3_879)
        )));
        assert!(!is_code(&format!(
            "{}{}",
            "a".repeat(4_000),
            "(".repeat(1_000)
        )));
    }

    #[test]
    fn the_median_difference_of_the_example() {
        // contracts/analysis.md §8: 100 thousandths.
        let example = step(
            false,
            3_000,
            vec![
                block(StepKind::Answer, 0, false, Some(300)),
                block(StepKind::Result, 5_356, false, None),
            ],
        );
        assert_eq!(median_difference(&[example]), Some(100));
    }

    #[test]
    fn an_even_number_takes_the_mean_of_the_two_in_the_middle() {
        let of = |room| {
            step(
                false,
                room,
                vec![block(StepKind::Answer, 0, false, Some(1_000))],
            )
        };
        // 0, 1000/3 -> 250, 500, 1000.
        let steps = [of(1_000), of(800), of(2_000), of(500)];
        assert_eq!(median_difference(&steps), Some(375));
    }

    #[test]
    fn a_boundary_and_a_step_without_growth_are_left_out() {
        let answer = vec![block(StepKind::Answer, 0, false, Some(10))];
        let none = [
            step(true, 100, answer.clone()),
            step(false, 0, answer.clone()),
            step(false, -5, answer),
            step(false, 100, vec![]),
        ];
        assert_eq!(median_difference(&none), None);
        assert_eq!(median_difference(&[]), None);
    }
}
