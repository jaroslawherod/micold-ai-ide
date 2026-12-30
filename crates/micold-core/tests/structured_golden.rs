//! #2740 T007 — Claude golden tests: every recorded stream-json fixture through `parse_line`, and
//! the user-message encoder, pinned byte for byte before the `StructuredBackend` seam (T008) moves
//! anything. A change to Claude's decoding shows up here as a diff, never silently.
//!
//! Regenerate on purpose with `UPDATE_GOLDEN=1 cargo test -p micold-core --test main structured_golden`.

use micold_core::sessions::structured::attachment::admit;
use micold_core::sessions::structured::{encode_user_message, parse_line};

use crate::stream_json::{
    lines_of, COMMAND_RECORDED, EFFORT_RECORDED, PROMPT_RECORDED, RECORDED, RECORDED_941,
};

const EXTRA: [&str; 5] = [
    "edit-turn",
    "markdown-turn",
    "tolerance",
    "insights-tolerance",
    "resume-init",
];

fn golden_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/stream-json/golden")
        .join(name)
}

/// Compare `actual` with the golden file, or rewrite it when `UPDATE_GOLDEN` is set.
fn check(name: &str, actual: &str) {
    let path = golden_path(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, actual).expect("the golden file writes");
        return;
    }
    let want = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("golden {} reads: {e}", path.display()));
    assert_eq!(actual, want, "golden {name} drifted");
}

#[test]
fn every_recorded_fixture_parses_to_its_golden_events() {
    let all = RECORDED
        .iter()
        .chain(&RECORDED_941)
        .chain(&COMMAND_RECORDED)
        .chain(&EFFORT_RECORDED)
        .chain(&PROMPT_RECORDED)
        .chain(&EXTRA);
    let mut seen = std::collections::BTreeSet::new();
    for name in all.filter(|name| seen.insert(**name)) {
        let events: String = lines_of(name)
            .iter()
            .map(|line| {
                let event = serde_json::to_string(&parse_line(line)).expect("an event serialises");
                format!("{event}\n")
            })
            .collect();
        assert!(!events.is_empty(), "{name} holds lines");
        check(&format!("{name}.events.jsonl"), &events);
    }
}

const ID: uuid::Uuid = uuid::Uuid::from_u128(0x4000_8000_0000_0000_0001);

#[test]
fn user_messages_encode_to_the_golden_lines() {
    let cases = [
        ("plain", "hello"),
        ("multiline", "line one\nline two\n"),
        ("quotes-and-unicode", "say \"hi\" \\ \u{3c0} \u{1f600}"),
        ("slash", "/compact now"),
        ("blank", "   "),
    ];
    let mut out = String::new();
    for (label, text) in cases {
        out.push_str(&format!("{label}: {}", encode_user_message(text, &[], ID)));
    }
    let image = admit(&[], "p.png", b"\x89PNG\r\n\x1a\n-".to_vec()).expect("a picture");
    out.push_str(&format!(
        "image: {}",
        encode_user_message("look", std::slice::from_ref(&image), ID)
    ));
    check("user-messages.txt", &out);
}
