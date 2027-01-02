//! Shared by the structured-session tests (feature 938, research R12): a stand-in `claude` that
//! speaks stream-json over pipes, compiled and put first on `PATH` the way `support/history.rs`'s
//! `fake_cli` is, and helpers to script it and read what it recorded.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

#[allow(clippy::duplicate_mod)] // shared by sibling support modules in one test crate
#[path = "stand_in_build.rs"]
pub mod stand_in_build;
#[allow(unused_imports)]
pub use stand_in_build::scratch_home;

use micold_core::sessions::auto_compact::COMPACTION_VARS;
use micold_core::sessions::session::AiCli;

const STAND_IN: &str = "claude";

/// The variables of Claude Code that say whether and when it compacts by itself (#3229).
pub const COMPACTION: &[&str] = &COMPACTION_VARS;

/// The stand-in `claude`. At start it writes, in its cwd, its arguments to `argv-record` (one per
/// line), its cwd to `cwd-record` and `TERM`, `PATH`, the four variables of auto-compact ([`COMPACTION`],
/// #3229), the git author's and every `MICOLD_*` variable to `env-record` (`NAME=value`, sorted; `NAME` alone when unset), `CLAUDE_CODE_FORWARD_SUBAGENT_TEXT`
/// to `forward-record` (the same form, feature 944), its pid to `pid-record`, appends
/// one line to `starts-record` (one per start), and from then on appends every stdin line to
/// `stdin-record`. Then it runs `.fake-stream`, one line at a time:
///
/// - `replay <file>` writes the file's bytes to stdout line by line, as they are, a trailing
///   partial line included;
/// - `pause <ms>` sleeps; `await-stdin` blocks until one more stdin line arrived;
/// - `turn <file>` waits for the next stdin `user` line, then does `transcript <file>` with
///   `__MESSAGE__` standing for that line's text (#3141);
/// - `transcript <file>` appends the file's records to the session's transcript and writes its
///   `result` lines to stdout (#3141);
/// - `stderr <text>` writes the text and a line end to stderr; `exit <code>` exits;
/// - `run <line>` runs the shell line below the session, as the CLI's own tool does, and writes what
///   it printed to `run-record` once it ended;
/// - `prompt <file>` POSTs the file (one JSON-RPC message) to the tool server its `--mcp-config`
///   file names, with that file's bearer, over HTTP/1.1 with `Connection: close`, and appends the
///   reply's `content[0].text` (or `<no reply>` when the connection closed without one) to
///   `prompt-record`, one line each (#942 R13); `prompt-async <file>` does the same on a thread,
///   so several calls are held at once while the script goes on;
/// - `control success`, `control error <code> <text>` and `control none` wait for the next
///   `control_request` line on stdin (skipping any other line) and answer it with a
///   `control_response` for its `request_id` (#942 contracts/claude-permission.md *Mode change*):
///   `success` with `response.mode` set to the requested mode, `error` with the `error` text and
///   `error_code`, `none` with nothing; an answer is noted in `order-record` (`control`) before it
///   is written, as each prompt-tool answer is (`answer`) once it came, so a test sees which was
///   first;
/// - `status <mode>` writes a `system`/`status` line reporting `permissionMode` `<mode>`;
/// - `await-file <name>` blocks until the test creates `<name>` in the cwd, so a test holds a turn
///   open (#941 T023);
/// - `on-message <file>` replays the file once for each later stdin `user` line, one turn per
///   message, skipping every other line (#941 T023); `on-message-gated <file>` does the same, but
///   before the n-th message's replay (counted from 1) it waits for `turn-<n>` in the cwd, so a
///   test decides when each turn's result is written. Neither returns while stdin is open;
/// - `on-interrupt <file>`: on each later stdin `control_request` `interrupt` line, write P-4's
///   `control_response` `success` for its `request_id`, then replay the file without its own
///   `control_response` lines, so each interrupted turn ends with the file's `result` (#941 T034);
///   every other line is skipped, so a user line opens a turn that only an interrupt ends. Does
///   not return while stdin is open;
/// - `ignore-interrupt <file>`: `on-message-gated <file>`, named for what the tests use it for: an
///   interrupt is recorded and nothing else is done with it, so only `turn-<n>` ends a turn;
/// - `on-message-stoppable <file>\t<interrupted>`: a turn per later stdin `user` line that ends either
///   way: with `<file>` once `turn-<n>` exists, or as `on-interrupt <interrupted>` once an interrupt
///   came, so one process is stopped and then answers (#3001);
/// - `receipting <file>\t<interrupted>` takes messages during a turn and tells of each by its `uuid`
///   with a `command_lifecycle` line, as #3218's research recorded (S-1, S-5, S-6, S-8). A message
///   is `queued` at once. A turn begins with `started` for its message and runs a command; the k-th
///   command of the process returns once `pause-<k>` exists, and each message queued then is
///   `started`, but for a slash command, and another command runs. `turn-<n>` ends the n-th turn with
///   `<file>`, and what is still queued begins the next: the plain messages up to a slash command
///   together, a slash command alone. An interrupt ends the turn as `on-interrupt <interrupted>`.
///   Every text `started` is appended to `received-record`, every queued one to `queued-record`. While `receipts-late` exists no line is
///   written; when `cancel-queued` exists the next pause `cancelled`s what is queued. While
///   `own-turn` exists and no other turn is open, the CLI is in a turn it began itself, which ends
///   with `<file>`;
/// - `initialize` waits for the daemon's `initialize` control request and answers it with
///   `command-initialize.jsonl`'s recorded answer for its `request_id` (#943 R12);
///   `initialize error <code> <text>` refuses it instead. Without the directive it is never answered
///   (silent), so a suite that does not ask for the list sees no note in its events;
/// - `reply <text>\t<file>` makes a later `on-message` replay `<file>` instead of its own file for a
///   user message whose text is exactly `<text>` (`/compact` → `command-compact.jsonl`, #943 R12);
///   `on-message` with no file replays only those;
/// - `models <name>…` answers every later `set_model` control request on stdin (#943 T035), from
///   the stdin reader, whatever the script is doing: a name in the list is accepted with
///   `model-change.jsonl`'s `success` shape naming it, any other refused with
///   `model-refused.jsonl`'s `error` (`Model '<name>' not found`, `not_found`); `models` with no
///   name refuses all. Each accepted model is reported in every later `init` line the stand-in
///   writes (`replay`, `on-message`), in place of the recorded one. A `set_model` request is
///   recorded like every stdin line but, once `models` ran, reaches no other directive;
/// - `efforts <level>…` answers every later `apply_flag_settings` control request on stdin (#1554
///   T013), from the stdin reader, whatever the script is doing: an `effortLevel` in the list, or
///   `null`, gets P-1's `success` with no `response` body; any other level an `error`
///   (`apply_flag_settings: unknown effort level '<level>'`); `efforts` with no level refuses all.
///   Once `efforts` ran, such a request is recorded like every stdin line but reaches no other
///   directive;
/// - `initialize-effort <value> <none|level,…>` rewrites model `<value>`'s effort fields in the
///   answer a later `initialize` directive gives (#1554 T013): `none` → `supportsEffort: false`
///   and no levels, else `supportsEffort: true` and those levels, in order;
/// - after an `on-message` user message whose text is exactly `/clear` (#943 T040), the next `init`
///   line written that names a conversation id (as `command-clear.jsonl`'s post-clear `init` does;
///   the recorded `<SESSION_ID>` placeholder is none) is that conversation's start: the stand-in
///   records it, as `claude` does, in a transcript file under `CLAUDE_CONFIG_DIR` in `claude`'s
///   layout (`projects/<cwd with non-alphanumerics as '-'>/<id>.jsonl`), one `{}` line, which does
///   not open with the `/clear` command;
/// - any other line is written to stdout as it is, with a line end.
///
/// An `initialize` request is recorded like every stdin line, in order, but never reaches
/// `await-stdin`, `control` or `on-message`: only the `initialize` directive reads it.
///
/// A stdin line containing `CLOSE-STDIN` is recorded and then the stand-in closes its stdin and
/// reads no more (`stdin-closed` is written once it did), so the daemon's next write to it fails while the process runs on (#941 T024).
///
/// When the script ends it idles until killed. A `.fake-slow-start` file in the cwd delays the
/// reading of the script by that many milliseconds.
const STAND_IN_SOURCE: &str = r##"
use std::io::{BufRead, Write};
use std::sync::{mpsc, Mutex};

/// The `models` directive's accept list (`None` until it ran) and the last model accepted.
struct Models {
    accept: Mutex<Option<Vec<String>>>,
    accepted: Mutex<Option<String>>,
}

static MODELS: Models = Models {
    accept: Mutex::new(None),
    accepted: Mutex::new(None),
};

/// The `efforts` directive's accept list (`None` until it ran, #1554 T013).
static EFFORTS: Mutex<Option<Vec<String>>> = Mutex::new(None);

/// The `initialize-effort` directives so far: a model's value and its effort fields' JSON.
static INITIALIZE_EFFORTS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// Run a `models` or `efforts` directive: set its accept list. `false` for any other directive.
fn set_answers(cmd: &str, arg: &str) -> bool {
    let accept = Some(arg.split_whitespace().map(str::to_string).collect());
    match cmd {
        "models" => *MODELS.accept.lock().unwrap() = accept,
        "efforts" => *EFFORTS.lock().unwrap() = accept,
        _ => return false,
    }
    true
}

/// Answer an `apply_flag_settings` request when the `efforts` directive ran; `false` leaves it to
/// the script.
fn answer_apply_effort(line: &str) -> bool {
    if !line.contains("\"control_request\"") || !line.contains("\"subtype\":\"apply_flag_settings\"") {
        return false;
    }
    let accept = EFFORTS.lock().unwrap().clone();
    let Some(accept) = accept else { return false };
    let id = string_after(line, "request_id").unwrap_or_default();
    let level = if line.contains("\"effortLevel\":null") {
        None
    } else {
        string_after(line, "effortLevel")
    };
    let answer = match level {
        Some(level) if !accept.contains(&level) => format!(
            "{{\"type\":\"control_response\",\"response\":{{\"subtype\":\"error\",\"request_id\":\"{id}\",\"error\":\"apply_flag_settings: unknown effort level '{level}'\"}}}}"
        ),
        _ => format!(
            "{{\"type\":\"control_response\",\"response\":{{\"subtype\":\"success\",\"request_id\":\"{id}\"}}}}"
        ),
    };
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{answer}");
    let _ = out.flush();
    true
}

/// `answer`, the recorded `initialize` answer, with each `initialize-effort` directive's model's
/// `supportsEffort` and `supportedEffortLevels` replaced.
fn with_initialize_efforts(mut answer: String) -> String {
    for (value, fields) in INITIALIZE_EFFORTS.lock().unwrap().iter() {
        let Some(start) = answer.find(&format!("{{\"value\":\"{value}\"")) else { continue };
        let end = start + answer[start..].find('}').expect("a model object ends");
        let model = &answer[start..end];
        let from = model.find(",\"supportsEffort\"").expect("the model reports effort");
        let to = model.find(",\"supportsAdaptiveThinking\"").expect("the next field");
        answer.replace_range(start + from..start + to, fields);
    }
    answer
}

/// Set by a `/clear` user message: the next `init` naming a conversation starts it (#943 T040).
static CLEARED: Mutex<bool> = Mutex::new(false);

/// After a `/clear`, record the conversation the `init` line `text` names, as `claude` does.
fn record_cleared_conversation(text: &str) {
    if !text.contains("\"subtype\":\"init\"") {
        return;
    }
    let Some(id) = string_after(text, "session_id") else { return };
    let named = id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    let mut cleared = CLEARED.lock().unwrap();
    if !*cleared || !named {
        return;
    }
    *cleared = false;
    let (Some(config), Ok(cwd)) = (std::env::var_os("CLAUDE_CONFIG_DIR"), std::env::current_dir())
    else {
        return;
    };
    let key: String = cwd
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let dir = std::path::Path::new(&config).join("projects").join(key);
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(format!("{id}.jsonl")), "{}\n");
}

/// `transcript <file>`: the file's `result` lines go to stdout, every other line is appended where
/// the real CLI writes the session's transcript, `__SESSION__` and `__NOW__` filled in (#3141).
fn transcript(out: &mut std::io::Stdout, file: &str, message: &str) {
    let args: Vec<String> = std::env::args().collect();
    let session = args
        .windows(2)
        .find(|w| w[0] == "--session-id" || w[0] == "--resume")
        .map(|w| w[1].clone())
        .expect("a session id");
    let config = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").expect("HOME")).join(".claude")
        });
    let cwd = std::env::current_dir().expect("a cwd");
    let key: String = cwd
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let dir = config.join("projects").join(key);
    std::fs::create_dir_all(&dir).expect("the transcript's directory");
    let mut written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(format!("{session}.jsonl")))
        .expect("the transcript");
    let prepared = std::fs::read_to_string(file).expect("read the prepared conversation");
    for line in prepared.lines() {
        let line = line
            .replace("__SESSION__", &session)
            .replace("__NOW__", &now())
            .replace("__CWD__", &cwd.to_string_lossy())
            .replace("__MESSAGE__", message);
        if line.contains("\"type\":\"result\"") {
            let _ = writeln!(out, "{line}");
            let _ = out.flush();
        } else {
            let _ = writeln!(written, "{line}");
        }
    }
}

/// The message's text as it stands in the line, still escaped as a JSON string.
fn escaped_text(line: &str) -> &str {
    let Some(at) = line.find("\"text\":\"") else {
        return "";
    };
    let rest = &line[at + 8..];
    let mut escaped = false;
    for (at, c) in rest.char_indices() {
        match c {
            '"' if !escaped => return &rest[..at],
            '\\' => escaped = !escaped,
            _ => escaped = false,
        }
    }
    rest
}

/// The time now as a transcript writes it (civil date from days since 1970).
fn now() -> String {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let (secs, millis) = (since.as_secs() as i64, since.subsec_millis());
    let (days, of_day) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        of_day / 3600,
        of_day / 60 % 60,
        of_day % 60
    )
}

/// Answer a `set_model` request when the `models` directive ran; `false` leaves it to the script.
fn answer_set_model(line: &str) -> bool {
    if !line.contains("\"control_request\"") || !line.contains("\"subtype\":\"set_model\"") {
        return false;
    }
    let accept = MODELS.accept.lock().unwrap().clone();
    let Some(accept) = accept else { return false };
    let id = string_after(line, "request_id").unwrap_or_default();
    let model = string_after(line, "model").unwrap_or_default();
    let answer = if accept.contains(&model) {
        *MODELS.accepted.lock().unwrap() = Some(model.clone());
        format!(
            "{{\"type\":\"control_response\",\"response\":{{\"subtype\":\"success\",\"request_id\":\"{id}\",\"response\":{{\"model\":\"{model}\"}}}}}}"
        )
    } else {
        format!(
            "{{\"type\":\"control_response\",\"response\":{{\"subtype\":\"error\",\"request_id\":\"{id}\",\"error\":\"Model '{model}' not found\",\"error_code\":\"not_found\"}}}}"
        )
    };
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{answer}");
    let _ = out.flush();
    true
}

/// `piece`, a line the stand-in is about to write, with an `init` line's model replaced by the
/// last one accepted; after a `/clear`, an `init` naming a conversation records it.
fn reported(piece: &[u8]) -> Vec<u8> {
    let accepted = MODELS.accepted.lock().unwrap().clone();
    let text = String::from_utf8_lossy(piece);
    record_cleared_conversation(&text);
    match accepted {
        Some(model) if text.contains("\"subtype\":\"init\"") => {
            let Some(at) = text.find("\"model\":\"") else { return piece.to_vec() };
            let start = at + "\"model\":\"".len();
            let end = text[start..].find('"').map_or(start, |n| start + n);
            format!("{}{}{}", &text[..start], model, &text[end..]).into_bytes()
        }
        _ => piece.to_vec(),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The daemon's sign-in check runs in its own cwd, the crate's directory: it is no start.
    if args.first().is_some_and(|a| a == "auth") {
        return;
    }
    let _ = std::fs::write("argv-record", args.join("\n") + "\n");
    let cwd = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default();
    let _ = std::fs::write("cwd-record", cwd + "\n");
    let mut env: Vec<String> = std::env::vars()
        .filter(|(k, _)| ["MICOLD_", "GIT_AUTHOR_", "GIT_COMMITTER_"].iter().any(|p| k.starts_with(p)))
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    for name in ["TERM", "PATH"].iter().chain(COMPACTION) {
        env.push(match std::env::var(name) {
            Ok(v) => format!("{name}={v}"),
            Err(_) => name.to_string(),
        });
    }
    env.sort();
    let _ = std::fs::write("env-record", env.join("\n") + "\n");
    let forward = match std::env::var("CLAUDE_CODE_FORWARD_SUBAGENT_TEXT") {
        Ok(v) => format!("CLAUDE_CODE_FORWARD_SUBAGENT_TEXT={v}"),
        Err(_) => "CLAUDE_CODE_FORWARD_SUBAGENT_TEXT".to_string(),
    };
    let _ = std::fs::write("forward-record", forward + "\n");
    let _ = std::fs::write("pid-record", format!("{}\n", std::process::id()));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("starts-record") {
        let _ = writeln!(f, "start {}", std::process::id());
    }

    // `.fake-slow-start` holds how long this start is, in ms, before it reads its script: a loaded
    // machine, for a test (#3321).
    if let Ok(ms) = std::fs::read_to_string(".fake-slow-start") {
        std::thread::sleep(std::time::Duration::from_millis(ms.trim().parse().unwrap_or(0)));
    }

    let script = std::fs::read_to_string(".fake-stream").unwrap_or_default();
    // The script's leading `models` and `efforts` lines take effect before stdin is read, so a
    // request written as soon as the process started is answered as the script says.
    for line in script.lines() {
        let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
        if !set_answers(cmd, arg) {
            break;
        }
    }

    let (lines_tx, lines_rx) = mpsc::channel::<String>();
    let (init_tx, init_rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            let Ok(line) = line else { break };
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open("stdin-record")
            {
                // One write per line: two stand-ins sharing a folder never interleave halves.
                let _ = f.write_all(format!("{line}\n").as_bytes());
            }
            let close = line.contains("CLOSE-STDIN");
            if line.contains("\"control_request\"") && line.contains("\"subtype\":\"initialize\"") {
                let _ = init_tx.send(line);
                continue;
            }
            if answer_set_model(&line) || answer_apply_effort(&line) {
                continue;
            }
            let _ = lines_tx.send(line);
            if close {
                close_stdin();
                let _ = std::fs::write("stdin-closed", "");
                break;
            }
        }
    });

    let mut out = std::io::stdout();
    let mut replies: Vec<(String, String)> = Vec::new();
    for line in script.lines() {
        let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
        match cmd {
            "replay" => {
                let bytes = std::fs::read(arg).expect("read the fixture");
                for piece in bytes.split_inclusive(|b| *b == b'\n') {
                    let _ = out.write_all(&reported(piece));
                    let _ = out.flush();
                }
            }
            "pause" => std::thread::sleep(std::time::Duration::from_millis(arg.parse().unwrap_or(0))),
            "await-stdin" => {
                let _ = lines_rx.recv();
            }
            "stderr" => {
                let _ = writeln!(std::io::stderr(), "{arg}");
            }
            "run" => {
                let ran = std::process::Command::new("sh").args(["-c", arg]).output();
                let printed = ran.map(|o| [o.stdout, o.stderr].concat()).unwrap_or_default();
                let _ = std::fs::write("run-record.new", printed);
                let _ = std::fs::rename("run-record.new", "run-record");
            }
            "exit" => {
                let _ = out.flush();
                std::process::exit(arg.parse().unwrap_or(0));
            }
            "transcript" => transcript(&mut out, arg, ""),
            "turn" => {
                while let Ok(line) = lines_rx.recv() {
                    if line.contains("\"type\":\"user\"") {
                        transcript(&mut out, arg, escaped_text(&line));
                        break;
                    }
                }
            }
            "control" => control(&lines_rx, &mut out, arg),
            "models" | "efforts" => {
                set_answers(cmd, arg);
            }
            "initialize-effort" => {
                let (value, levels) = arg.split_once(' ').unwrap_or((arg, "none"));
                let fields = match levels {
                    "none" => ",\"supportsEffort\":false,\"supportedEffortLevels\":[]".to_string(),
                    levels => format!(
                        ",\"supportsEffort\":true,\"supportedEffortLevels\":[{}]",
                        levels.split(',').map(|l| format!("\"{l}\"")).collect::<Vec<_>>().join(",")
                    ),
                };
                INITIALIZE_EFFORTS.lock().unwrap().push((value.to_string(), fields));
            }
            "initialize" => initialize(&init_rx, &mut out, arg),
            "reply" => {
                if let Some((text, file)) = arg.split_once('\t') {
                    replies.push((text.to_string(), file.to_string()));
                }
            }
            "status" => {
                let _ = writeln!(
                    out,
                    "{{\"type\":\"system\",\"subtype\":\"status\",\"permissionMode\":\"{arg}\"}}"
                );
            }
            "await-file" => {
                while !std::path::Path::new(arg).exists() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            }
            "on-message" => on_message(&lines_rx, &mut out, arg, &replies, false),
            "on-message-gated" | "ignore-interrupt" => {
                on_message(&lines_rx, &mut out, arg, &replies, true)
            }
            "on-interrupt" => on_interrupt(&lines_rx, &mut out, arg),
            "on-message-stoppable" => {
                if let Some((file, interrupted)) = arg.split_once('\t') {
                    on_message_stoppable(&lines_rx, &mut out, file, interrupted);
                }
            }
            "receipting" => {
                if let Some((file, interrupted)) = arg.split_once('\t') {
                    receipting(&lines_rx, &mut out, file, interrupted);
                }
            }
            "prompt" => prompt(&args, arg),
            "prompt-async" => {
                let (args, file) = (args.clone(), arg.to_string());
                std::thread::spawn(move || prompt(&args, &file));
            }
            _ => {
                let _ = writeln!(out, "{line}");
            }
        }
        let _ = out.flush();
    }
    loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
}

/// Close this process's stdin, so a write to it fails.
#[cfg(unix)]
fn close_stdin() {
    extern "C" {
        fn close(fd: i32) -> i32;
    }
    // SAFETY: fd 0 is this process's stdin; nothing reads it after this.
    unsafe {
        close(0);
    }
}


/// For each later stdin `user` line, replay `file`, or the `replies` file for its text: one turn
/// per message; a message with neither gets no turn. `gated`: the n-th waits for `turn-<n>` in the
/// cwd first.
fn on_message(
    lines: &mpsc::Receiver<String>,
    out: &mut impl Write,
    file: &str,
    replies: &[(String, String)],
    gated: bool,
) {
    let mut n = 0;
    while let Ok(line) = lines.recv() {
        if !line.contains("\"type\":\"user\"") {
            continue;
        }
        n += 1;
        if gated {
            let gate = format!("turn-{n}");
            while !std::path::Path::new(&gate).exists() {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        let text = line
            .find("\"text\":\"")
            .map(|at| json_string(&line[at + 8..]))
            .unwrap_or_default();
        if text == "/clear" {
            *CLEARED.lock().unwrap() = true;
        }
        let file = replies
            .iter()
            .find(|(said, _)| *said == text)
            .map_or(file, |(_, reply)| reply.as_str());
        if file.is_empty() {
            continue;
        }
        let bytes = std::fs::read(file).expect("read the fixture");
        for piece in bytes.split_inclusive(|b| *b == b'\n') {
            let _ = out.write_all(&reported(piece));
            let _ = out.flush();
        }
    }
}

/// For each later stdin `interrupt` control request: answer it, then replay `file` without its
/// `control_response` lines (P-4).
fn on_interrupt(lines: &mpsc::Receiver<String>, out: &mut impl Write, file: &str) {
    while let Ok(line) = lines.recv() {
        interrupted(&line, out, file);
    }
}

/// `line` as `on-interrupt <file>` takes it; `false` for one that is no interrupt.
fn interrupted(line: &str, out: &mut impl Write, file: &str) -> bool {
    if !line.contains("\"control_request\"") || !line.contains("\"interrupt\"") {
        return false;
    }
    let id = string_after(line, "request_id").unwrap_or_default();
    let _ = writeln!(
        out,
        "{{\"type\":\"control_response\",\"response\":{{\"subtype\":\"success\",\"request_id\":\"{id}\",\"response\":{{\"still_queued\":[]}}}}}}"
    );
    let text = std::fs::read_to_string(file).expect("read the fixture");
    for piece in text.split_inclusive('\n') {
        if !piece.contains("\"control_response\"") {
            let _ = out.write_all(piece.as_bytes());
            let _ = out.flush();
        }
    }
    true
}

/// One turn per later stdin `user` line, the n-th ended with `file` once `turn-<n>` exists or with
/// `stopped` once an interrupt came ([`interrupted`]).
fn on_message_stoppable(
    lines: &mpsc::Receiver<String>,
    out: &mut impl Write,
    file: &str,
    stopped: &str,
) {
    let mut n = 0;
    while let Ok(line) = lines.recv() {
        if !line.contains("\"type\":\"user\"") {
            continue;
        }
        n += 1;
        let gate = format!("turn-{n}");
        loop {
            if std::path::Path::new(&gate).exists() {
                let _ = out.write_all(&std::fs::read(file).expect("read the fixture"));
                let _ = out.flush();
                break;
            }
            match lines.recv_timeout(std::time::Duration::from_millis(5)) {
                Ok(line) if interrupted(&line, out, stopped) => break,
                Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

/// One `command_lifecycle` line of `message`, its uuid and its text.
fn lifecycle(out: &mut impl Write, message: &(String, String), state: &str) {
    let _ = writeln!(
        out,
        "{{\"type\":\"command_lifecycle\",\"command_uuid\":\"{}\",\"state\":\"{state}\"}}",
        message.0
    );
    let _ = out.flush();
    if state == "started" {
        record_line("received-record", &message.1);
    }
}

fn record_line(file: &str, text: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = f.write_all(format!("{text}\n").as_bytes());
    }
}

/// The agent starts its `k`-th command.
fn command(out: &mut impl Write, k: usize) {
    let _ = writeln!(
        out,
        "{{\"type\":\"assistant\",\"message\":{{\"id\":\"msg_c{k}\",\"role\":\"assistant\",\"content\":[{{\"type\":\"tool_use\",\"id\":\"toolu_c{k}\",\"name\":\"Bash\",\"input\":{{}}}}]}},\"parent_tool_use_id\":null}}"
    );
    let _ = out.flush();
}

/// The `receipting` directive.
fn receipting(lines: &mpsc::Receiver<String>, out: &mut impl Write, file: &str, stopped: &str) {
    let exists = |name: &str| std::path::Path::new(name).exists();
    let slash = |message: &(String, String)| message.1.trim_start().starts_with('/');
    let mut queued: Vec<(String, String)> = Vec::new();
    let mut open: Vec<(String, String)> = Vec::new();
    let (mut turn, mut commands, mut own) = (0, 1, false);
    loop {
        let mut wait = std::time::Duration::from_millis(5);
        // A message written just before the command returns is in the CLI's queue when it does.
        let pause = !open.is_empty() && exists(&format!("pause-{commands}"));
        if pause {
            std::thread::sleep(std::time::Duration::from_millis(30));
            wait = std::time::Duration::ZERO;
        }
        loop {
            let line = match lines.recv_timeout(wait) {
                Ok(line) => line,
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            };
            wait = std::time::Duration::ZERO;
            if line.contains("\"type\":\"user\"") {
                while exists("receipts-late") {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                let text = line
                    .find("\"text\":\"")
                    .map(|at| json_string(&line[at + 8..]))
                    .unwrap_or_default();
                let message = (string_after(&line, "uuid").unwrap_or_default(), text);
                lifecycle(out, &message, "queued");
                record_line("queued-record", &message.1);
                queued.push(message);
                if open.is_empty() {
                    // The first message starts its turn, and what follows finds it running.
                    break;
                }
            } else if !open.is_empty() && line.contains("\"control_request\"") {
                // #3218, research R4 *Remaining race*: the turn ended before the interrupt was
                // read, and the CLI had started its next one with what it was handed.
                if exists("interrupt-late") {
                    for message in open.drain(..) {
                        lifecycle(out, &message, "completed");
                    }
                    let _ = out.write_all(&std::fs::read(file).expect("read the fixture"));
                    let _ = out.flush();
                    open = std::mem::take(&mut queued);
                    open.iter().for_each(|m| lifecycle(out, m, "started"));
                    turn += 1;
                }
                if !interrupted(&line, out, stopped) {
                    continue;
                }
                for message in open.drain(..) {
                    lifecycle(out, &message, "cancelled");
                }
                commands += 1;
            }
        }
        if own || (open.is_empty() && exists("own-turn")) {
            own = exists("own-turn");
            if !own {
                let _ = out.write_all(&std::fs::read(file).expect("read the fixture"));
                let _ = out.flush();
            }
            continue;
        }
        if open.is_empty() {
            let plain = queued.iter().take_while(|m| !slash(m)).count();
            open = queued.drain(..plain.max(1).min(queued.len())).collect();
            if !open.is_empty() {
                turn += 1;
                open.iter().for_each(|m| lifecycle(out, m, "started"));
                command(out, commands);
            }
            continue;
        }
        if pause {
            let _ = writeln!(
                out,
                "{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":[{{\"type\":\"tool_result\",\"tool_use_id\":\"toolu_c{commands}\",\"content\":\"done\"}}]}},\"parent_tool_use_id\":null}}"
            );
            let (stay, now): (Vec<_>, Vec<_>) = queued.drain(..).partition(slash);
            queued = stay;
            let cancel = exists("cancel-queued");
            for message in now {
                lifecycle(out, &message, if cancel { "cancelled" } else { "started" });
                if !cancel {
                    open.push(message);
                }
            }
            commands += 1;
            command(out, commands);
        }
        if exists(&format!("turn-{turn}")) {
            for message in open.drain(..) {
                lifecycle(out, &message, "completed");
            }
            let _ = out.write_all(&std::fs::read(file).expect("read the fixture"));
            let _ = out.flush();
            commands += 1;
        }
    }
}

/// Wait for the daemon's `initialize` request and answer it as `how` says: the recorded answer
/// (`""`) or `error <code> <text>`.
fn initialize(requests: &mpsc::Receiver<String>, out: &mut impl Write, how: &str) {
    let Ok(request) = requests.recv() else { return };
    let id = string_after(&request, "request_id").unwrap_or_default();
    let answer = match how.split_once(' ') {
        Some(("error", rest)) => {
            let (code, text) = rest.split_once(' ').unwrap_or((rest, ""));
            format!(
                "{{\"type\":\"control_response\",\"response\":{{\"subtype\":\"error\",\"request_id\":\"{id}\",\"error\":\"{text}\",\"error_code\":\"{code}\"}}}}"
            )
        }
        _ => {
            let recorded = std::fs::read_to_string(INITIALIZE_ANSWER).expect("read the recorded answer");
            recorded
                .lines()
                .find(|line| line.contains("\"control_response\"") && line.contains("\"commands\""))
                .expect("the recorded answer")
                .replace("\"request_id\":\"micold-1\"", &format!("\"request_id\":\"{id}\""))
        }
    };
    let answer = with_initialize_efforts(answer);
    let _ = writeln!(out, "{answer}");
}

/// Wait for the next `control_request` line on stdin and answer it as `how` says: `success`,
/// `error <code> <text>` or `none`.
fn control(lines: &mpsc::Receiver<String>, out: &mut impl Write, how: &str) {
    let request = loop {
        match lines.recv() {
            Ok(line) if line.contains("\"control_request\"") => break line,
            Ok(_) => continue,
            Err(_) => return,
        }
    };
    let id = string_after(&request, "request_id").unwrap_or_default();
    let mode = string_after(&request, "mode").unwrap_or_default();
    let (kind, rest) = how.split_once(' ').unwrap_or((how, ""));
    let answer = match kind {
        "success" => format!(
            "{{\"type\":\"control_response\",\"response\":{{\"subtype\":\"success\",\"request_id\":\"{id}\",\"response\":{{\"mode\":\"{mode}\"}}}}}}"
        ),
        "error" => {
            let (code, text) = rest.split_once(' ').unwrap_or((rest, ""));
            format!(
                "{{\"type\":\"control_response\",\"response\":{{\"subtype\":\"error\",\"request_id\":\"{id}\",\"error\":\"{text}\",\"error_code\":\"{code}\"}}}}"
            )
        }
        _ => return,
    };
    note_order("control");
    let _ = writeln!(out, "{answer}");
}

/// Append `what` to `order-record`.
fn note_order(what: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("order-record") {
        let _ = writeln!(f, "{what}");
    }
}

/// The string value of the first `"key": "…"` in `text` (the binding file is pretty JSON).
fn string_after(text: &str, key: &str) -> Option<String> {
    let at = text.find(&format!("\"{key}\""))? + key.len() + 2;
    let rest = &text[at..];
    let open = rest.find('"')? + 1;
    let close = rest[open..].find('"')? + open;
    Some(rest[open..close].to_string())
}

/// The JSON string starting just after its opening quote in `text`, unescaped.
fn json_string(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('b') => out.push('\u{8}'),
                Some('f') => out.push('\u{c}'),
                Some('u') => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let code = u32::from_str_radix(&hex, 16).unwrap_or(0xfffd);
                    out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                }
                Some(other) => out.push(other),
                None => break,
            },
            c => out.push(c),
        }
    }
    out
}

/// Make the prompt-tool call in `file` and record its answer.
fn prompt(args: &[String], file: &str) {
    let answer = call_tool_server(args, file).unwrap_or_else(|| "<no reply>".to_string());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("prompt-record") {
        let _ = f.write_all(format!("{answer}\n").as_bytes());
    }
    note_order("answer");
}

fn call_tool_server(args: &[String], file: &str) -> Option<String> {
    use std::io::Read;
    let config_at = args.iter().position(|a| a == "--mcp-config")? + 1;
    let config = std::fs::read_to_string(args.get(config_at)?).ok()?;
    let url = string_after(&config, "url")?;
    let bearer = string_after(&config, "Authorization")?;
    let rest = url.strip_prefix("http://")?;
    let (host, path) = rest.split_once('/')?;
    let body = std::fs::read_to_string(file).ok()?;
    let mut stream = std::net::TcpStream::connect(host).ok()?;
    let request = format!(
        "POST /{path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nAuthorization: {bearer}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut reply = Vec::new();
    let _ = stream.read_to_end(&mut reply);
    let reply = String::from_utf8_lossy(&reply).into_owned();
    let (_head, json) = reply.split_once("\r\n\r\n")?;
    let key = "\"text\":\"";
    let at = json.find(key)? + key.len();
    Some(json_string(&json[at..]))
}
"##;

/// The directory of the compiled stand-in `claude`, `PATH` left as it is.
pub fn stand_in_dir() -> PathBuf {
    let answer = fixture("command-initialize.jsonl");
    let source_text = format!(
        "const INITIALIZE_ANSWER: &str = {:?};\nconst COMPACTION: &[&str] = &{COMPACTION:?};\n\
         {STAND_IN_SOURCE}",
        answer.display().to_string()
    );
    stand_in_build::stand_in_dir(&source_text, STAND_IN)
}

/// Compile the stand-in and put its directory first on `PATH`, once per test process. Every test
/// calls this first, so the one change of the process-wide variables happens before any test reads
/// them.
pub fn fake_stream_cli() {
    static READY: OnceLock<PathBuf> = OnceLock::new();
    READY.get_or_init(|| {
        let dir = stand_in_dir();
        let mut path = vec![dir.clone()];
        path.extend(
            std::env::var_os("PATH")
                .iter()
                .flat_map(std::env::split_paths),
        );
        std::env::set_var("PATH", std::env::join_paths(path).unwrap());
        for name in COMPACTION {
            std::env::remove_var(name);
        }
        #[cfg(unix)]
        std::env::set_var("SHELL", "/bin/sh");
        assert!(AiCli::ClaudeCode
            .provider()
            .is_available(&micold_core::sessions::provider::process_path()));
        dir
    });
}

/// A recorded fixture of `micold-core/tests/fixtures/stream-json`.
pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../micold-core/tests/fixtures/stream-json")
        .join(name)
}

/// The five recorded fixtures (SC-001).
pub const RECORDED: [&str; 5] = [
    "text-turn.jsonl",
    "tool-turn.jsonl",
    "partial-deltas.jsonl",
    "error-result.jsonl",
    "resume-init.jsonl",
];

/// Whether `line`, read from a stand-in's stdin, is the daemon's `initialize` request (#943 R1).
pub fn is_initialize(line: &str) -> bool {
    line.contains("\"control_request\"") && line.contains("\"subtype\":\"initialize\"")
}

/// The stdin lines the stand-in in `dir` recorded so far, but the `initialize` request every
/// structured spawn writes first (#943 R1); none when it recorded nothing.
pub fn stdin_lines(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("stdin-record"))
        .unwrap_or_default()
        .lines()
        .filter(|line| !is_initialize(line))
        .map(str::to_owned)
        .collect()
}

/// The `receipting` directive with the recorded text turn and interrupted turn.
pub fn receipting() -> String {
    format!(
        "receipting {}\t{}\n",
        fixture("text-turn.jsonl").display(),
        fixture("interrupt-turn.jsonl").display()
    )
}

/// The texts the stand-in in `dir` gave to its agent, in order ([`receipting`]).
pub fn received_texts(dir: &Path) -> Vec<String> {
    recorded_lines(dir, "received-record")
}

/// The texts a `receipting` stand-in has queued, in arrival order.
pub fn queued_texts(dir: &Path) -> Vec<String> {
    recorded_lines(dir, "queued-record")
}

fn recorded_lines(dir: &Path, file: &str) -> Vec<String> {
    std::fs::read_to_string(dir.join(file))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// A `reply` directive: a later `on-message` replays the fixture `name` for a message `text`.
pub fn reply(text: &str, name: &str) -> String {
    format!("reply {text}\t{}\n", fixture(name).display())
}

/// What the stand-in does at its next start in `dir`.
pub fn stream_script(dir: &Path, directives: &str) {
    std::fs::write(dir.join(".fake-stream"), directives).expect("write .fake-stream");
}

/// A record the stand-in wrote in `dir`, once it exists and is complete, within 10 s.
pub fn record(dir: &Path, name: &str) -> String {
    let file = dir.join(name);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(text) = std::fs::read_to_string(&file) {
            if text.ends_with('\n') {
                return text;
            }
        }
        assert!(
            Instant::now() < deadline,
            "{} never appeared",
            file.display()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The fixture's lines as the parser sees them: every complete line, then a trailing partial one.
pub fn fixture_lines(name: &str) -> Vec<String> {
    let bytes = std::fs::read(fixture(name)).expect("read the fixture");
    let mut splitter = micold_core::sessions::structured::LineSplitter::default();
    let mut lines = splitter.push(&bytes);
    lines.extend(splitter.finish());
    lines
}

/// How many times the stand-in has started in `dir`.
pub fn starts(dir: &Path) -> usize {
    std::fs::read_to_string(dir.join("starts-record"))
        .map(|text| text.lines().count())
        .unwrap_or(0)
}

/// Remove what an earlier start of the stand-in recorded in `dir`.
pub fn clear_records(dir: &Path) {
    for name in [
        "argv-record",
        "cwd-record",
        "env-record",
        "forward-record",
        "pid-record",
        "stdin-record",
        "prompt-record",
        "order-record",
        "run-record",
    ] {
        let _ = std::fs::remove_file(dir.join(name));
    }
}

/// One event as a viewing client received it.
#[derive(Debug, Clone)]
pub struct Received {
    pub event: micold_core::sessions::structured::SequencedEvent,
    /// The `live` flag of the message that carried it.
    pub live: bool,
    /// The `omitted` count of that message.
    pub omitted: u64,
    pub at: Instant,
}

/// A client of `state` that follows the events of `id`, as the orchestrator does for a web page.
pub async fn viewer(
    state: &std::sync::Arc<micold_daemon::platform::state::DaemonState>,
    project: &Path,
    id: micold_core::sessions::session::SessionId,
) -> crate::conn::Client {
    use micold_core::platform::protocol::messages::ClientMsg;
    viewing_with(
        state,
        ClientMsg::ReadStructuredEvents {
            project: project.to_path_buf(),
            session: id,
            follow: true,
        },
    )
    .await
}

/// A client of `state` that has sent `view`.
async fn viewing_with(
    state: &std::sync::Arc<micold_daemon::platform::state::DaemonState>,
    view: micold_core::platform::protocol::messages::ClientMsg,
) -> crate::conn::Client {
    use futures_util::SinkExt;
    use micold_core::platform::protocol::codec::Frame;
    let mut client = crate::conn::connect_as(state, "test-client").await;
    client
        .send(Frame::Control(view))
        .await
        .expect("the view is sent");
    client
}

/// One `StructuredEvents` message as a viewing client received it.
#[derive(Debug, Clone)]
pub struct Message {
    pub omitted: u64,
    pub events: Vec<micold_core::sessions::structured::SequencedEvent>,
    pub live: bool,
    pub more: bool,
    pub at: Instant,
}

/// The `StructuredEvents` messages of `id` that `client` receives until `done` holds for them,
/// within 15 s.
pub async fn messages_until(
    client: &mut crate::conn::Client,
    id: micold_core::sessions::session::SessionId,
    done: impl Fn(&[Message]) -> bool,
) -> Vec<Message> {
    use futures_util::StreamExt;
    use micold_core::platform::protocol::codec::Frame;
    use micold_core::platform::protocol::messages::DaemonMsg;
    let mut got = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while !done(&got) {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        assert!(!left.is_zero(), "the events never completed: {got:#?}");
        match tokio::time::timeout(left, client.next()).await {
            Ok(Some(Ok(Frame::Control(DaemonMsg::StructuredEvents {
                session,
                omitted,
                events,
                live,
                more,
            })))) => {
                assert_eq!(session, id, "only the viewed session's events");
                got.push(Message {
                    omitted,
                    events,
                    live,
                    more,
                    at: Instant::now(),
                });
            }
            Ok(Some(Ok(_))) | Err(_) => {}
            Ok(Some(Err(e))) => panic!("codec error: {e:?}"),
            Ok(None) => panic!("the connection closed"),
        }
    }
    got
}

/// Every event of `messages`, each with the flags of the message that carried it.
pub fn received(messages: &[Message]) -> Vec<Received> {
    messages
        .iter()
        .flat_map(|m| {
            m.events.iter().map(|event| Received {
                event: event.clone(),
                live: m.live,
                omitted: m.omitted,
                at: m.at,
            })
        })
        .collect()
}

/// The `StructuredEvents` of `id` that `client` receives until `done` holds for them, within 15 s.
pub async fn events_until(
    client: &mut crate::conn::Client,
    id: micold_core::sessions::session::SessionId,
    done: impl Fn(&[Received]) -> bool,
) -> Vec<Received> {
    received(&messages_until(client, id, |messages| done(&received(messages))).await)
}

/// The events the parser makes of the fixture `name`, in order.
pub fn fixture_events(name: &str) -> Vec<micold_core::sessions::structured::StructuredEvent> {
    fixture_lines(name)
        .iter()
        .map(|line| micold_core::sessions::structured::parse_line(line))
        .collect()
}

/// The events of `got`, without their seq.
pub fn events_of(got: &[Received]) -> Vec<micold_core::sessions::structured::StructuredEvent> {
    got.iter().map(|r| r.event.event.clone()).collect()
}

/// Whether the seqs of `got` strictly increase.
pub fn seqs_increase(got: &[Received]) -> bool {
    got.windows(2).all(|w| w[0].event.seq < w[1].event.seq)
}

/// A structured Claude Code session record at `location`.
pub fn structured_session(
    location: micold_core::sessions::session::SessionLocation,
) -> micold_core::sessions::session::Session {
    let mut session = micold_core::sessions::session::Session::start_new_of_kind(
        location,
        AiCli::ClaudeCode,
        micold_core::sessions::session::SessionKind::Structured,
    );
    session.set_mode(micold_core::sessions::session::TerminalMode::AiCli);
    session
}

/// The answers the stand-in in `dir` recorded for its prompt-tool calls, once there are `n`,
/// within 15 s.
pub fn prompt_answers(dir: &Path, n: usize) -> Vec<serde_json::Value> {
    let file = dir.join("prompt-record");
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        if text.ends_with('\n') && lines.len() >= n {
            return lines
                .iter()
                .map(|line| {
                    serde_json::from_str(line)
                        .unwrap_or_else(|e| panic!("an answer is JSON ({e}): {line}"))
                })
                .collect();
        }
        assert!(
            Instant::now() < deadline,
            "{n} prompt answers never appeared: {text:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// How many answers the stand-in in `dir` has recorded so far.
pub fn prompt_answer_count(dir: &Path) -> usize {
    std::fs::read_to_string(dir.join("prompt-record"))
        .map(|text| text.lines().count())
        .unwrap_or(0)
}

/// Write the JSON-RPC `tools/call` of the prompt tool for `tool_name` with `input` to `dir/name`,
/// for a `prompt <file>` directive; returns the file's path.
pub fn prompt_call_file(
    dir: &Path,
    name: &str,
    tool_name: &str,
    input: serde_json::Value,
    tool_use_id: &str,
) -> PathBuf {
    let call = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "permission_prompt",
            "arguments": {"tool_name": tool_name, "input": input, "tool_use_id": tool_use_id},
            "_meta": {"claudecode/toolUseId": tool_use_id},
        },
    });
    let path = dir.join(name);
    std::fs::write(&path, call.to_string()).expect("write the prompt call");
    path
}
