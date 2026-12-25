//! What a session's terminal keeps, as the agent tools read it: `Framer::plain_tail`, behind
//! `read_session_output`, spans scrollback and screen (FR-019, research R11; U194-U197), and each
//! session keeps its own history up to its own limit.

use std::time::{Duration, Instant};

use micold_core::sessions::session::SessionId;
use micold_daemon::sessions::framer::Framer;
use micold_daemon::sessions::supervisor::PtySession;
use portable_pty::CommandBuilder;

use crate::support;
use support::DrivenTerm;

/// How often the flooded terminal is framed.
const FRAME_INTERVAL: Duration = Duration::from_millis(16);

const ROWS: u16 = 24;
const COLS: u16 = 80;

/// A shell that prints `<marker>_1 … <marker>_<count>` as fast as it can, then idles so the PTY
/// stays open (EOF would end the stream and stop the clock early).
fn flood(marker: &str, count: usize) -> CommandBuilder {
    #[cfg(unix)]
    let mut cmd = {
        let mut cmd = CommandBuilder::new("sh");
        cmd.arg("-c");
        cmd.arg(format!(
            "i=1; while [ $i -le {count} ]; do echo {marker}_$i; i=$((i+1)); done; sleep 60"
        ));
        cmd
    };
    cmd.cwd(std::env::temp_dir());
    cmd
}

#[test]
fn each_session_keeps_its_own_capped_history_under_a_flood() {
    // A small cap so the flood blows past it by two orders of magnitude, and a second session that
    // does nothing but sit on its own output while the first is hammered.
    const CAP: usize = 100;
    const LINES: usize = 5_000;

    let noisy = SessionId::new();
    let quiet = SessionId::new();
    let noisy = PtySession::spawn(noisy, flood("noisy", LINES), CAP, Some((COLS, ROWS)))
        .expect("spawn noisy");
    let quiet =
        PtySession::spawn(quiet, flood("quiet", 3), CAP, Some((COLS, ROWS))).expect("spawn quiet");

    // Wait for the flood to finish (its last line on screen), framing as we go so evictions are
    // observed the way a viewing client would observe them.
    let mut noisy_framer = Framer::new(SessionId::new());
    let mut quiet_framer = Framer::new(SessionId::new());
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut done = false;
    while Instant::now() < deadline && !done {
        std::thread::sleep(FRAME_INTERVAL);
        let f = noisy_framer.frame(noisy.term(), false, None);
        done = f
            .lines
            .iter()
            .any(|l| l.text.contains(&format!("noisy_{LINES}")));
        let _ = quiet_framer.frame(quiet.term(), false, None);
    }
    assert!(done, "the flood never reached its last line");

    let n = noisy_framer.frame(noisy.term(), true, None);
    let retained = n.viewport_top.0 - n.oldest_available.0 + ROWS as i64;
    assert!(
        retained <= (CAP + ROWS as usize) as i64,
        "the flooded session retained {retained} lines, past its cap+screen ({})",
        CAP + ROWS as usize
    );
    // The flood really did overrun the cap: its last line is on screen (asserted above, so all
    // `LINES` of them were emitted, in order) while the retained window is two orders of magnitude
    // smaller — at least `LINES - retained` lines were discarded oldest-first.
    assert!(
        (retained as usize) < LINES,
        "retained {retained} of {LINES} — the flood never exceeded the cap"
    );
    // Deliberately *not* asserted: that `oldest_available` has advanced past 0. The watermark only
    // moves as evictions are observed between frames, and a 5k-line burst can land entirely inside
    // one 16 ms window — in which case every eviction happened before the first frame and is
    // unobservable by construction (`slow_client.rs` says the same). Asserting it made this test
    // pass under `cargo test`'s default parallelism, which slowed the flood enough to spread it
    // over several frames, and fail under `--test-threads=1`. Retention is the property; the
    // watermark is the framer's bookkeeping about it.

    // The quiet session is untouched by its neighbour: its own three lines, none of the flood, and
    // a history nowhere near the cap.
    let q = quiet_framer.frame(quiet.term(), true, None);
    let text: String = q.lines.iter().map(|l| l.text.as_str()).collect::<String>();
    // Printed so the evidence note quotes measurements rather than the assertion's mere absence.
    println!(
        "cap: {LINES} lines flooded into a {CAP}-line cap retained {retained} lines \
         (cap+screen = {}), oldest surviving id {}; the untouched neighbour's oldest is still {}",
        CAP + ROWS as usize,
        n.oldest_available.0,
        q.oldest_available.0
    );
    assert!(
        text.contains("quiet_3"),
        "the quiet session lost its output"
    );
    assert!(
        !text.contains("noisy_"),
        "the flood leaked into the other session"
    );
    assert_eq!(
        q.oldest_available.0, 0,
        "the quiet session evicted history it never produced — the cap is not per-session"
    );

    let _ = noisy.kill();
    let _ = quiet.kill();
}

fn numbered(range: std::ops::Range<usize>) -> Vec<String> {
    range.map(|i| format!("line{i}")).collect()
}

/// U194: the tail spans scrollback and screen, oldest first, and ends at the last line written —
/// the rows of the screen the process has not reached yet are not output.
#[test]
fn plain_tail_returns_the_last_n_lines_of_scrollback_plus_screen() {
    let mut vt = DrivenTerm::new(80, 24, 10_000);
    let framer = Framer::new(SessionId::new());
    vt.feed_lines(0, 300); // far more than one screen: most of it is scrollback

    let (lines, truncated) = framer.plain_tail(&vt.term, 5);
    assert_eq!(lines, numbered(295..300));
    assert!(truncated, "295 older lines exist");

    // 40 lines cross the boundary between the 24-row screen and the scrollback above it.
    let (lines, _) = framer.plain_tail(&vt.term, 40);
    assert_eq!(lines, numbered(260..300));
}

/// U194: never more than N, whatever N is.
#[test]
fn plain_tail_never_returns_more_than_n_lines() {
    let mut vt = DrivenTerm::new(80, 24, 10_000);
    let framer = Framer::new(SessionId::new());
    vt.feed_lines(0, 3_000);
    for n in [1, 2, 23, 24, 25, 200, 2_000] {
        let (lines, truncated) = framer.plain_tail(&vt.term, n);
        assert_eq!(lines.len(), n, "n = {n}");
        assert_eq!(
            lines.last().map(String::as_str),
            Some("line2999"),
            "n = {n}"
        );
        assert!(truncated, "n = {n}");
    }
}

/// U195: the grid holds cells, not bytes, so colour and cursor sequences leave no trace; padding
/// to the right edge is dropped, and a blank line between two lines is kept.
#[test]
fn plain_tail_lines_carry_no_escape_sequences_and_are_right_trimmed() {
    let mut vt = DrivenTerm::new(80, 24, 10_000);
    let framer = Framer::new(SessionId::new());
    vt.feed("\x1b[1;31mred\x1b[0m and plain   \r\n");
    vt.feed("\r\n");
    vt.feed("\x1b]8;;https://example.test\x1b\\link\x1b]8;;\x1b\\\r\n");
    vt.feed("  indented\x1b[K\r\n");
    vt.feed("a\tb\r\n");
    vt.feed("日本語 ok\r\n");

    let (lines, truncated) = framer.plain_tail(&vt.term, 200);
    assert_eq!(
        lines,
        [
            "red and plain",
            "",
            "link",
            "  indented",
            "a       b",
            "日本語 ok",
        ]
    );
    assert!(!truncated);
    for line in &lines {
        assert!(
            !line.chars().any(char::is_control),
            "a control character reached the text: {line:?}"
        );
    }
}

/// U195: a cursor-addressed redraw is read as it is shown, not as the bytes that drew it.
#[test]
fn plain_tail_reads_what_the_screen_shows_after_a_redraw() {
    let mut vt = DrivenTerm::new(80, 24, 10_000);
    let framer = Framer::new(SessionId::new());
    vt.feed("working...\r\n");
    // Back to the first row, erase it, write the final text.
    vt.feed("\x1b[1;1H\x1b[2Kdone\r\n");

    let (lines, truncated) = framer.plain_tail(&vt.term, 200);
    assert_eq!(lines, ["done"]);
    assert!(!truncated);
}

/// U196 (EC-16): `truncated` says older lines exist beyond the ones returned.
#[test]
fn plain_tail_is_truncated_when_older_lines_exist_beyond_n() {
    let mut vt = DrivenTerm::new(80, 24, 10_000);
    let framer = Framer::new(SessionId::new());
    vt.feed_lines(0, 3);

    let (lines, truncated) = framer.plain_tail(&vt.term, 2);
    assert_eq!(lines, numbered(1..3));
    assert!(truncated, "line0 is older than what was returned");
}

/// U196: lines the scrollback limit already discarded count as older lines too, once the framer
/// has seen them leave.
#[test]
fn plain_tail_is_truncated_when_the_scrollback_limit_discarded_older_lines() {
    let mut vt = DrivenTerm::new(80, 24, 100);
    let mut framer = Framer::new(SessionId::new());
    vt.feed_lines(0, 50);
    let _ = framer.frame(&vt.term, true, None);
    vt.feed_lines(50, 250);
    let _ = framer.frame(&vt.term, false, None);

    let (lines, truncated) = framer.plain_tail(&vt.term, 2_000);
    assert!(
        lines.len() < 300,
        "the limit discarded lines: {}",
        lines.len()
    );
    assert_eq!(lines.last().map(String::as_str), Some("line299"));
    assert!(
        truncated,
        "everything retained was returned, but older lines existed and were discarded"
    );
}

/// U197: when the whole content fits, nothing older exists.
#[test]
fn plain_tail_is_not_truncated_when_the_whole_content_fits_in_n() {
    let mut vt = DrivenTerm::new(80, 24, 10_000);
    let framer = Framer::new(SessionId::new());
    vt.feed_lines(0, 3);

    for n in [3, 4, 200] {
        let (lines, truncated) = framer.plain_tail(&vt.term, n);
        assert_eq!(lines, numbered(0..3), "n = {n}");
        assert!(!truncated, "n = {n}: exactly the whole content");
    }
}

/// A session that has shown nothing has no lines, and nothing older than none.
#[test]
fn plain_tail_of_an_empty_terminal_is_empty() {
    let vt = DrivenTerm::new(80, 24, 10_000);
    let framer = Framer::new(SessionId::new());

    assert_eq!(framer.plain_tail(&vt.term, 200), (Vec::new(), false));
}

/// The visible text of a full frame (rows in order), for content assertions.
fn frame_text(frame: &micold_core::platform::protocol::grid::GridFrame) -> String {
    let mut lines: Vec<_> = frame.lines.iter().collect();
    lines.sort_by_key(|l| l.id.0);
    lines
        .iter()
        .map(|l| l.text.trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_full_frame_shows_what_came_while_nobody_framed() {
    let rows = 24;
    let mut vt = DrivenTerm::new(80, rows, 10_000);
    let mut framer = Framer::new(SessionId::new());

    vt.feed_lines(0, rows);
    let _ = framer.frame(&vt.term, false, None);

    // More output arrives with nobody framing it.
    vt.feed_lines(rows, 500);

    let snap = framer.frame(&vt.term, true, None);
    assert!(snap.full, "a full frame, not a delta");
    assert_eq!(snap.lines.len(), rows, "snapshot is the whole screen");

    // The snapshot reflects the CURRENT screen — output nobody framed is present, and the
    // stale lines are gone from the viewport.
    let text = frame_text(&snap);
    assert!(
        text.contains(&format!("line{}", rows + 499)),
        "latest output must be in the snapshot"
    );
    assert!(
        !text.contains("line0\n") && !text.starts_with("line0"),
        "the first top line should have scrolled out of the viewport"
    );

    // Scrollback is bounded: the oldest retained line never predates the retention window.
    assert!(
        snap.oldest_available.0 >= 0,
        "oldest_available is a real watermark"
    );
    assert!(
        snap.viewport_top.0 > snap.oldest_available.0,
        "there is retained history behind the viewport"
    );
}
