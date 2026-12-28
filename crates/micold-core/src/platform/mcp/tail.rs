//! The end of a session's output, as one `read_session_output` reply holds it: the daemon, for a
//! terminal or a transcript, and the orchestrator bound their replies by this.

/// The most bytes of text one `read_session_output` reply holds (#2902): a reply stays in the
/// reader's context, and a line has no bound of its own.
pub const MAX_TAIL_BYTES: usize = 16 * 1024;

/// The last `n` of `lines` that fit in [`MAX_TAIL_BYTES`], and whether anything was left out. A
/// newest line longer than that keeps its end.
pub fn tail(mut lines: Vec<String>, n: usize) -> (Vec<String>, bool) {
    let cut = lines.len().saturating_sub(n);
    let mut bytes = 0usize;
    let mut keep_from = lines.len();
    for (i, line) in lines.iter().enumerate().skip(cut).rev() {
        bytes = bytes.saturating_add(line.len());
        if bytes > MAX_TAIL_BYTES {
            break;
        }
        keep_from = i;
    }
    if keep_from == lines.len() && n > 0 {
        if let Some(mut last) = lines.pop() {
            let start = last.ceil_char_boundary(last.len() - MAX_TAIL_BYTES);
            return (vec![last.split_off(start)], true);
        }
    }
    (lines.split_off(keep_from), keep_from > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_keeps_the_last_lines_and_says_when_it_cut() {
        let lines: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(tail(lines.clone(), 2), (vec!["b".into(), "c".into()], true));
        assert_eq!(tail(lines.clone(), 5), (lines, false));
    }

    #[test]
    fn tail_drops_the_oldest_lines_past_the_byte_cap() {
        let big = "x".repeat(MAX_TAIL_BYTES / 2 + 1);
        let lines = vec!["old".to_owned(), big.clone(), big.clone()];
        assert_eq!(tail(lines, 10), (vec![big], true));
    }

    #[test]
    fn a_reply_holds_at_most_16_kib_and_keeps_the_end_of_a_line_longer_than_that() {
        assert_eq!(MAX_TAIL_BYTES, 16 * 1024);
        let long = format!("{}é end", "x".repeat(MAX_TAIL_BYTES));
        let (kept, cut) = tail(vec![long], 1);
        assert!(cut);
        assert!(kept[0].len() <= MAX_TAIL_BYTES, "{}", kept[0].len());
        assert!(kept[0].ends_with("é end"));
    }
}
