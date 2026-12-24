//! FR-008: the orchestrator never dials a daemon. Daemons dial it, so nothing under the orchestrator's
//! source may call `connect`, `Stream::connect`, `open_pipe`, `dial` or a `connect_*` helper (the client
//! side of a local socket or a Windows pipe), or reach a module that dials. The one allowed route to a
//! dial is `singleton::acquire`, which probes the orchestrator's *own* socket to see whether
//! another orchestrator holds it: a self-probe, not a daemon. This is the source-level half of the
//! proof; `netns.rs` is the runtime half.

use std::path::{Path, PathBuf};

/// The directories and files whose source must hold no outbound call, from the workspace root: the
/// orchestrator crate, and the core rules it is made of.
const SCANNED: [&str; 10] = [
    "crates/micold-orchestrator/src",
    "crates/micold-core/src/access",
    "crates/micold-core/src/coordination",
    "crates/micold-core/src/fleet",
    "crates/micold-core/src/platform/backend.rs",
    "crates/micold-core/src/platform/limits.rs",
    "crates/micold-core/src/platform/metrics.rs",
    "crates/micold-core/src/platform/ratelimit.rs",
    "crates/micold-core/src/workspaces/multi_repository.rs",
    "crates/micold-core/src/workspaces/repository.rs",
];

/// Parts of the scanned directories that are not the orchestrator: what a client or a daemon uses in
/// the core `fleet` domain (they start a daemon and dial it), and the stand-in daemon of the e2e
/// suites, which dials the orchestrator. Everything else is scanned, a new file too.
const NOT_THE_ORCHESTRATOR: [&str; 8] = [
    "crates/micold-core/src/fleet/connect.rs",
    "crates/micold-core/src/fleet/kube",
    "crates/micold-core/src/fleet/link_status.rs",
    "crates/micold-core/src/fleet/provision",
    "crates/micold-core/src/fleet/sandbox",
    "crates/micold-core/src/fleet/spawn.rs",
    "crates/micold-core/src/fleet/ssh",
    "crates/micold-orchestrator/src/fleet/e2e_link.rs",
];

/// Calls that open a connection. Matched as whole words, so `Stream::connect` is caught by `connect`
/// and `disconnect` or `connected` are not.
const FORBIDDEN: [&str; 4] = ["connect", "Stream::connect", "open_pipe", "dial"];

/// Prefixes of identifiers that dial (`connect_daemon`, `connect_to`): matched at a word start.
const FORBIDDEN_PREFIXES: [&str; 1] = ["connect_"];

/// Modules that dial, so any path into them is forbidden, except the allow-listed items below.
const FORBIDDEN_PATHS: [&str; 3] = ["fleet::connect", "fleet::remote", "platform::singleton::"];

/// The self-probe: `singleton::acquire` and its result type (see the module doc).
const ALLOWED_PATHS: [&str; 2] = [
    "platform::singleton::acquire",
    "platform::singleton::Acquisition",
];

/// The daemon's retry and status rules (#1725) live in the core `fleet` domain under a name
/// that says what they are for. The file is pure: it holds no I/O at all, which
/// [`the_dialer_rules_file_holds_no_io`] checks, so the scan skips it and the line declaring it.
const PURE_DIAL_RULES: &str = "crates/micold-core/src/fleet/dial.rs";

/// The lines of the core `fleet/mod.rs` that declare [`PURE_DIAL_RULES`] and the client's dialer,
/// blanked before the scan.
const DECLARATIONS: [&str; 2] = ["pub mod dial;", "pub mod connect;"];

/// The SQL store (#1948) opens a database, never a daemon: its pool connecting to a SQLite file or
/// the operator's PostgreSQL is not covered by FR-008. Only those call sites, in this file,
/// are blanked before the scan, and only where the receiver is a sqlx type: a `.connect_with(`
/// that ends a chain started by [`DATABASE_POOL_BUILDER`], and the fully qualified
/// [`DATABASE_CONNECTION`]. Any other connect there is still reported. `netns.rs` still proves the
/// running orchestrator dials no daemon.
const DATABASE_FILE: &str = "crates/micold-orchestrator/src/platform/store.rs";

/// The sqlx pool builder whose chain may end in `.connect_with(`.
const DATABASE_POOL_BUILDER: &str = "AnyPoolOptions::new()";

/// The pool's connect call, allowed only on a [`DATABASE_POOL_BUILDER`] chain.
const DATABASE_POOL_CONNECT: &str = ".connect_with(";

/// The read-only schema check's single connection, by its full sqlx path.
const DATABASE_CONNECTION: &str = "sqlx::AnyConnection::connect(";

/// The expression `code[..end]` ends: back to the `;`, or the unclosed bracket, that starts it.
fn expression_before(code: &str, end: usize) -> &str {
    let mut depth = 0i32;
    for (i, c) in code[..end].char_indices().rev() {
        match c {
            ')' | ']' | '}' => depth += 1,
            '(' | '[' | '{' if depth == 0 => return &code[i + 1..end],
            '(' | '[' | '{' => depth -= 1,
            ';' if depth == 0 => return &code[i + 1..end],
            _ => {}
        }
    }
    &code[..end]
}

/// `source` (comments and strings already blanked) with the sqlx connect calls blanked.
fn blank_database_connects(code: &str) -> String {
    let mut out = code.replace(DATABASE_CONNECTION, &" ".repeat(DATABASE_CONNECTION.len()));
    let mut from = 0;
    while let Some(found) = out[from..].find(DATABASE_POOL_CONNECT) {
        let at = from + found;
        if expression_before(&out, at)
            .trim_start()
            .starts_with(DATABASE_POOL_BUILDER)
        {
            out.replace_range(
                at..at + DATABASE_POOL_CONNECT.len(),
                &" ".repeat(DATABASE_POOL_CONNECT.len()),
            );
        }
        from = at + DATABASE_POOL_CONNECT.len();
    }
    out
}

/// The ops listener's unit tests (#1983) dial the orchestrator's *own* `/healthz` listener on
/// loopback, a self-probe like `singleton::acquire`, never a daemon. Only that call, in this file,
/// is blanked before the scan, and only inside its test module.
const OPS_FILE: &str = "crates/micold-orchestrator/src/platform/ops.rs";

/// The ops tests' client call in [`OPS_FILE`].
const OPS_LINE: &str = "TcpStream::connect(addr)";

/// Where [`OPS_FILE`]'s unit tests start: only that part is blanked, so production code stays scanned.
const OPS_TESTS: &str = "#[cfg(test)]\npub(crate) mod tests";

/// `source` with [`OPS_LINE`] blanked in its `#[cfg(test)] pub(crate) mod tests` part only.
fn blank_ops_self_probe(source: &str) -> String {
    let at = source.find(OPS_TESTS).unwrap_or(source.len());
    let (code, tests) = source.split_at(at);
    format!(
        "{code}{}",
        tests.replace(OPS_LINE, &" ".repeat(OPS_LINE.len()))
    )
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the daemon crate sits two levels below the workspace root")
        .to_path_buf()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// `source` with comments and string literals blanked (newlines kept, so line numbers hold).
fn code_only(source: &str) -> String {
    let b: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let next = b.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < b.len() && b[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < b.len() {
                if b[i] == '/' && b.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if b[i] == '*' && b.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    out.push(blank(b[i]));
                    i += 1;
                }
            }
        } else if c == '\'' && char_literal_len(&b, i).is_some() {
            let len = char_literal_len(&b, i).unwrap();
            out.extend(std::iter::repeat_n(' ', len));
            i += len;
        } else if c == '"' || (c == 'r' && matches!(next, Some('"' | '#')) && raw_start(&b, i)) {
            let hashes = if c == 'r' {
                b[i + 1..].iter().take_while(|&&h| h == '#').count()
            } else {
                0
            };
            let mut closing = vec!['"'];
            closing.extend(std::iter::repeat_n('#', hashes));
            i += if c == 'r' { 2 + hashes } else { 1 };
            out.push(' ');
            while i < b.len() {
                if c == '"' && b[i] == '\\' {
                    out.push_str("  ");
                    i += 2;
                    continue;
                }
                if b[i..].starts_with(&closing) {
                    out.extend(std::iter::repeat_n(' ', closing.len()));
                    i += closing.len();
                    break;
                }
                out.push(blank(b[i]));
                i += 1;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// The length of the char literal starting at `i` (`'x'`, `'"'`, `'\n'`, `'\u{1F600}'`), or `None` when
/// the quote opens a lifetime.
fn char_literal_len(b: &[char], i: usize) -> Option<usize> {
    match (b.get(i + 1)?, b.get(i + 2)) {
        ('\\', _) => (i + 3..b.len().min(i + 14))
            .find(|&j| b[j] == '\'')
            .map(|j| j + 1 - i),
        (_, Some('\'')) => Some(3),
        _ => None,
    }
}

/// Whether the `r` at `i` opens a raw string (`r"` or `r#…#"`) rather than ending an identifier.
fn raw_start(b: &[char], i: usize) -> bool {
    let after = b[i + 1..].iter().find(|&&h| h != '#');
    after == Some(&'"') && !(i > 0 && (b[i - 1].is_alphanumeric() || b[i - 1] == '_'))
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Line numbers where `word` occurs delimited by non-identifier characters.
fn whole_word_lines(code: &str, word: &str) -> Vec<usize> {
    let mut lines = Vec::new();
    for (n, line) in code.lines().enumerate() {
        let mut from = 0;
        while let Some(at) = line[from..].find(word) {
            let start = from + at;
            let end = start + word.len();
            let before_ok = !line[..start].chars().next_back().is_some_and(is_word_char);
            let after_ok = !line[end..].chars().next().is_some_and(is_word_char);
            if before_ok && after_ok {
                lines.push(n + 1);
                break;
            }
            from = end;
        }
    }
    lines
}

/// Line numbers where an identifier starts with `prefix`.
fn prefix_lines(code: &str, prefix: &str) -> Vec<usize> {
    code.lines()
        .enumerate()
        .filter(|(_, line)| {
            line.match_indices(prefix)
                .any(|(at, _)| !line[..at].chars().next_back().is_some_and(is_word_char))
        })
        .map(|(n, _)| n + 1)
        .collect()
}

/// Line numbers of a forbidden module path that is not one of the allowed ones.
fn path_lines(code: &str, path: &str) -> Vec<usize> {
    code.lines()
        .enumerate()
        .filter(|(_, line)| {
            line.match_indices(path)
                .any(|(at, _)| !ALLOWED_PATHS.iter().any(|ok| line[at..].starts_with(ok)))
        })
        .map(|(n, _)| n + 1)
        .collect()
}

fn violations(source: &str) -> Vec<(usize, &'static str)> {
    let code = code_only(source);
    let mut found = Vec::new();
    for word in FORBIDDEN {
        found.extend(whole_word_lines(&code, word).into_iter().map(|l| (l, word)));
    }
    for prefix in FORBIDDEN_PREFIXES {
        found.extend(prefix_lines(&code, prefix).into_iter().map(|l| (l, prefix)));
    }
    for path in FORBIDDEN_PATHS {
        found.extend(path_lines(&code, path).into_iter().map(|l| (l, path)));
    }
    found.sort();
    found
}

#[test]
fn the_orchestrator_source_opens_no_outbound_connection() {
    let root = workspace_root();
    let mut files = Vec::new();
    for dir in SCANNED {
        let path = root.join(dir);
        if path.is_file() {
            files.push(path);
        } else {
            rust_files(&path, &mut files);
        }
    }
    assert!(
        files.len() >= 8,
        "found only {files:?}: the scan is not looking at the sources"
    );

    let mut report = Vec::new();
    for file in &files {
        if file.ends_with(PURE_DIAL_RULES)
            || NOT_THE_ORCHESTRATOR
                .iter()
                .any(|part| file.starts_with(root.join(part)))
        {
            continue;
        }
        let mut source = std::fs::read_to_string(file).unwrap();
        for line in DECLARATIONS {
            source = source.replace(line, &" ".repeat(line.len()));
        }
        // Only the store needs `code_only` here: `blank_database_connects` matches
        // code text, and `violations` strips comments and literals for every file anyway.
        if file.ends_with(DATABASE_FILE) {
            source = blank_database_connects(&code_only(&source));
        }
        if file.ends_with(OPS_FILE) {
            source = blank_ops_self_probe(&source);
        }
        for (line, word) in violations(&source) {
            report.push(format!("{}:{line}: `{word}`", file.display()));
        }
    }
    assert!(
        report.is_empty(),
        "outbound calls (FR-008):\n{}",
        report.join("\n")
    );
}

/// The file the scan skips may not grow an I/O dependency unnoticed.
#[test]
fn the_dialer_rules_file_holds_no_io() {
    let source = std::fs::read_to_string(workspace_root().join(PURE_DIAL_RULES)).unwrap();
    let code = code_only(&source);
    for word in [
        "tokio",
        "interprocess",
        "std::net",
        "std::os",
        "std::fs",
        "std::io",
    ] {
        assert!(!code.contains(word), "{PURE_DIAL_RULES} uses `{word}`");
    }
    assert_eq!(
        violations(&source),
        [],
        "{PURE_DIAL_RULES} holds a forbidden call or path"
    );
}

#[test]
fn the_scan_catches_a_call_and_ignores_comments_strings_and_longer_words() {
    let bad = "fn f() {\n    let s = Stream::connect(name).await;\n    open_pipe(p);\n}\n";
    assert_eq!(
        violations(bad),
        [(2, "Stream::connect"), (2, "connect"), (3, "open_pipe")]
    );
    let bad_method = "fn f() { sock.connect(addr); }";
    assert_eq!(violations(bad_method), [(1, "connect")]);
    assert_eq!(
        violations("fn f() { connect_daemon(); dial(); }"),
        [(1, "connect_"), (1, "dial")]
    );
    assert_eq!(
        violations(
            "use micold_daemon::fleet::remote::x; use micold_daemon::platform::singleton::probe;"
        ),
        [(1, "fleet::remote"), (1, "platform::singleton::")]
    );
    assert_eq!(
        violations("platform::singleton::acquire(&e); platform::singleton::Acquisition::Bound(b);"),
        []
    );
    // A `'"'` is a char, not the start of a string that would hide the call after it.
    assert_eq!(
        violations("let q = '\"'; sock.connect(a);"),
        [(1, "connect")]
    );
    assert_eq!(
        violations("fn f<'a>(x: &'a str) { connect(x) }"),
        [(1, "connect")]
    );

    let fine = concat!(
        "// connect here\n",
        "/* open_pipe /* nested connect */ still comment connect */\n",
        "let a = \"connect\"; let b = r#\"open_pipe \"quoted\" connect\"#;\n",
        "fn disconnect() { reconnect_later(); connected(); }\n",
    );
    assert_eq!(violations(fine), []);
}

#[test]
fn only_sqlx_connect_calls_are_blanked_in_the_database_directory() {
    let pool = "AnyPoolOptions::new()\n    .after_connect(|c, _| { f(c); g() })\n    .connect_with(any)\n    .await;";
    assert_eq!(violations(&blank_database_connects(pool)), []);
    let conn = "let c = sqlx::AnyConnection::connect(&url).await;";
    assert_eq!(violations(&blank_database_connects(conn)), []);

    let other = "let s = Client::new().connect_with(addr); std::net::TcpStream::connect(a);";
    assert_eq!(
        violations(&blank_database_connects(other)),
        [(1, "connect"), (1, "connect_")]
    );
    let after = "AnyPoolOptions::new().connect_with(a); sock.connect_with(b);";
    assert_eq!(
        violations(&blank_database_connects(after)),
        [(1, "connect_")]
    );
}

#[test]
fn ops_self_probe_is_blanked_only_in_the_test_module() {
    let source = format!("fn f() {{ {OPS_LINE}; }}\n{OPS_TESTS} {{ fn t() {{ {OPS_LINE}; }} }}\n");
    let blanked = blank_ops_self_probe(&source);
    assert_eq!(
        blanked.matches(OPS_LINE).count(),
        1,
        "a production dial in ops.rs must stay visible to the scan"
    );
    assert!(blanked.find(OPS_LINE) < blanked.find(OPS_TESTS));
}
