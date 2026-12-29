//! The process of the `micold` command (#3180, contracts/command.md): the helper mode
//! `agent-tools` that `<data>/bin/micold` starts in a session's shell. It reads the session's binding
//! file, posts one request to the tool server's `/command` route and prints the answer.
//!
//! Nothing it prints holds the credential or the content of the binding file. It never repeats a
//! call: once one is sent, no complete answer means that its outcome is unknown.

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use micold_core::platform::mcp::binding::TOOL_TIMEOUT_MS;
use micold_core::platform::mcp::command::{
    call_outcome, call_request, list_document, list_request, parse_args, parse_input,
    protocol_error, tool_document, Input, Outcome, Request, AGENT_TEXT, BINDING_VAR, COMMAND,
    MAX_REQUEST, ROUTE, USAGE,
};
use micold_core::platform::mcp::errors::OpError;
use micold_core::platform::mcp::jsonrpc::SERVER_NAME;
use serde_json::Value;

use crate::platform::{http, script_file};

/// The daemon's mode that this is.
pub const MODE: &str = "agent-tools";

/// How long the command waits for its server.
#[derive(Debug, Clone, Copy)]
struct Limits {
    connect: Duration,
    /// For a list or a description, after connecting.
    list: Duration,
    /// For a call, after connecting: as long as a terminal session's MCP call may take.
    call: Duration,
}

const LIMITS: Limits = Limits {
    connect: Duration::from_secs(5),
    list: Duration::from_secs(5),
    call: Duration::from_millis(TOOL_TIMEOUT_MS),
};

/// Put the command into `bin_dir`, as a script that starts `daemon`.
pub fn install(bin_dir: &Path, daemon: &Path) -> io::Result<()> {
    script_file::write(bin_dir, COMMAND, &script(daemon))
}

fn script(daemon: &Path) -> String {
    format!(
        "#!/bin/sh\n# Written by micold-daemon; do not edit (#3180).\nexec {} {MODE} \"$@\"\n",
        script_file::shell_quote(daemon)
    )
}

/// Write what a Copilot session is told of the command as an instructions directory under
/// `data_dir` (research R6); returns the directory.
pub fn install_instructions(data_dir: &Path) -> io::Result<PathBuf> {
    let dir = data_dir.join("agent-instructions");
    let text = format!("---\napplyTo: \"**\"\n---\n\n{AGENT_TEXT}\n");
    script_file::write(
        &dir.join(".github").join("instructions"),
        "micold.instructions.md",
        &text,
    )?;
    Ok(dir)
}

/// `agent-tools <arguments of micold>`; returns the process exit status.
pub fn main(args: &[OsString]) -> i32 {
    let binding = std::env::var_os(BINDING_VAR).filter(|file| !file.is_empty());
    run(
        args,
        binding.as_deref().map(Path::new),
        &LIMITS,
        &mut io::stdin(),
        &mut io::stdout(),
        &mut io::stderr(),
    )
}

fn run(
    args: &[OsString],
    binding: Option<&Path>,
    limits: &Limits,
    stdin: &mut dyn Read,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let mut called = false;
    let done = parse_args(args).and_then(|request| {
        if request == Request::Usage {
            return Ok(None);
        }
        called = matches!(request, Request::Call { .. });
        answer(request, binding, limits, stdin).map(Some)
    });
    let (outcome, _connection) = match done {
        Ok(None) => {
            return match print(stdout, USAGE) {
                Ok(()) => 0,
                Err(error) => not_written(stderr, called, &error),
            };
        }
        Ok(Some((outcome, connection))) => (outcome, Some(connection)),
        Err(error) => (Outcome::failure(&error), None),
    };
    // The connection is still open: the server ends a session that ends itself only once it closes.
    if outcome.is_success() {
        if let Err(error) = print(stdout, &outcome.line()) {
            return not_written(stderr, called, &error);
        }
    } else {
        // Without standard error there is nowhere to say more than the exit status does.
        let _ = print(stderr, &outcome.line());
    }
    outcome.exit_status()
}

/// Print `text`. A reader that is gone (`| head`) is no error of the command.
fn print(out: &mut dyn Write, text: &str) -> io::Result<()> {
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        done => done,
    }
}

/// Say on standard error that a success could not be written whole to standard output, and that a
/// call was `called` all the same; returns the exit status.
fn not_written(stderr: &mut dyn Write, called: bool, error: &io::Error) -> i32 {
    let made = if called {
        "the call was made, but its result"
    } else {
        "the text"
    };
    let why = format!("{made} could not be written to standard output: {error}");
    let failure = Outcome::failure(&OpError::service_error(why).with_code("output_not_written"));
    let _ = print(stderr, &failure.line());
    failure.exit_status()
}

/// Send `request` and read its answer; the connection stays open with the caller.
fn answer(
    request: Request,
    binding: Option<&Path>,
    limits: &Limits,
    stdin: &mut dyn Read,
) -> Result<(Outcome, TcpStream), OpError> {
    // The inputs are checked before anything else is done.
    let (body, wait) = match &request {
        Request::Call { name, input } => {
            let input = match input {
                Input::None => Value::Object(Default::default()),
                Input::Text(text) => parse_input(text)?,
                Input::Stdin => parse_input(&read_input(stdin)?)?,
            };
            (call_request(name, &input)?, limits.call)
        }
        _ => (list_request(), limits.list),
    };
    let binding = Binding::read(binding)?;
    let (answered, connection) = match exchange(&binding, &body, limits.connect, wait) {
        Ok(answered) => answered,
        Err(Fault::Refused(error)) => return Err(error),
        Err(Fault::NoAnswer(why)) => return Err(no_answer(&request, &why)),
    };
    let unreadable = || no_answer(&request, "its answer could not be read");
    let outcome = match &request {
        Request::Call { .. } => call_outcome(&answered).ok_or_else(unreadable)?,
        request => {
            if let Some(error) = protocol_error(&answered) {
                return Err(error);
            }
            let offer = &answered["result"];
            Outcome::Success(match request {
                Request::Describe(name) => tool_document(offer, name).ok_or_else(unreadable)??,
                _ => list_document(offer).ok_or_else(unreadable)?,
            })
        }
    };
    Ok((outcome, connection))
}

/// The whole of standard input, up to what a request may have.
fn read_input(stdin: &mut dyn Read) -> Result<String, OpError> {
    let mut bytes = Vec::new();
    stdin
        .take(MAX_REQUEST as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| OpError::invalid_input(format!("standard input could not be read: {e}")))?;
    if bytes.len() > MAX_REQUEST {
        return Err(OpError::invalid_input(format!(
            "standard input has more than {MAX_REQUEST} bytes"
        )));
    }
    String::from_utf8(bytes)
        .map_err(|_| OpError::invalid_input("standard input is not valid UTF-8"))
}

/// What the sent `request` ends with when no complete answer came.
fn no_answer(request: &Request, why: &str) -> OpError {
    match request {
        Request::Call { .. } => OpError::service_error(format!(
            "the call was sent, but {why}: its outcome is unknown, and the change may have been made"
        ))
        .with_code("outcome_unknown"),
        _ => OpError::not_connected(format!("the tool server was asked, but {why}")),
    }
}

/// How the session reaches the tool server.
struct Binding {
    url: String,
    credential: String,
}

impl Binding {
    /// The `micold` server of the session's binding `file`, at the command's route.
    fn read(file: Option<&Path>) -> Result<Self, OpError> {
        let file = file.ok_or_else(|| {
            OpError::not_connected("it was started without a connection to the tool server")
        })?;
        let bytes = std::fs::read(file).map_err(|e| {
            OpError::not_connected(format!("its binding is not there: {}", e.kind()))
        })?;
        serde_json::from_slice(&bytes)
            .ok()
            .and_then(|document: Value| {
                let server = &document["mcpServers"][SERVER_NAME];
                let base = server["url"].as_str()?.strip_suffix("/mcp")?;
                let header = server["headers"]["Authorization"].as_str()?;
                Some(Self {
                    url: format!("{base}{ROUTE}"),
                    credential: header.strip_prefix("Bearer ")?.to_owned(),
                })
            })
            .ok_or_else(|| OpError::not_connected("its binding is not usable"))
    }
}

/// Why there is no answer to read.
enum Fault {
    /// The request was not taken: nothing was done.
    Refused(OpError),
    /// It was sent and may have been done.
    NoAnswer(String),
}

/// Post `body` and read the JSON of the answer, `wait` at most.
fn exchange(
    binding: &Binding,
    body: &[u8],
    connect: Duration,
    wait: Duration,
) -> Result<(Value, TcpStream), Fault> {
    let refused = |why: String| Fault::Refused(OpError::not_connected(why));
    let mut post = http::Post::connect(&binding.url, connect)
        .map_err(|e| refused(format!("the tool server cannot be reached: {}", e.kind())))?;
    let deadline = Instant::now() + wait;
    let sent = post.send(&binding.credential, body, wait);
    let read = post.read_answer(deadline);
    match (read, sent) {
        (Ok((200, content)), _) => match serde_json::from_slice(&content) {
            Ok(answer) => Ok((answer, post.into_stream())),
            Err(_) => Err(Fault::NoAnswer("its answer could not be read".to_owned())),
        },
        (Ok((401, _)), _) => Err(refused(
            "the tool server does not accept its credential".to_owned(),
        )),
        (Ok((413, _)), _) => Err(Fault::Refused(OpError::invalid_input(
            "the call is larger than the tool server accepts",
        ))),
        (Ok((status, _)), _) => Err(refused(format!(
            "the tool server refused the request with status {status}"
        ))),
        (Err(_), Err(e)) => Err(refused(format!(
            "the request could not be sent: {}",
            e.kind()
        ))),
        (Err(e), Ok(())) => Err(Fault::NoAnswer(match e.kind() {
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => {
                format!("no answer came within {} s", wait.as_secs())
            }
            _ => "the connection ended before a complete answer".to_owned(),
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::thread::JoinHandle;

    use serde_json::json;

    const CREDENTIAL: &str = "0123456789abcdef";
    const SHORT: Limits = Limits {
        connect: Duration::from_secs(5),
        list: Duration::from_millis(300),
        call: Duration::from_millis(300),
    };

    /// One run of the command: its exit status, standard output and standard error.
    struct Run {
        status: i32,
        out: String,
        err: String,
    }

    impl Run {
        /// The `error` of a failed run, which printed nothing else and no secret.
        fn error(&self) -> Value {
            assert_eq!(self.out, "", "{}", self.err);
            assert!(!self.err.contains(CREDENTIAL), "{}", self.err);
            assert!(!self.err.contains("mcpServers"), "{}", self.err);
            assert_eq!(self.err.lines().count(), 1, "{}", self.err);
            serde_json::from_str::<Value>(&self.err).unwrap()["error"].take()
        }
    }

    fn run_with(args: &[&str], binding: Option<&Path>, stdin: &[u8]) -> Run {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = run(&args, binding, &SHORT, &mut &*stdin, &mut out, &mut err);
        Run {
            status,
            out: String::from_utf8(out).unwrap(),
            err: String::from_utf8(err).unwrap(),
        }
    }

    fn write_binding(dir: &tempfile::TempDir, addr: std::net::SocketAddr) -> PathBuf {
        let file = dir.path().join("binding.json");
        let document = json!({"mcpServers": {
            "micold-other": {"url": "http://127.0.0.1:1/u/other", "headers": {}},
            "micold": {"url": format!("http://{addr}/mcp"),
                "headers": {"Authorization": format!("Bearer {CREDENTIAL}")}},
        }});
        std::fs::write(&file, document.to_string()).unwrap();
        file
    }

    /// A server that reads each request whole, answers it with the next of `answers` and closes; the
    /// thread returns the requests it read.
    fn server(answers: Vec<Vec<u8>>) -> (PathBuf, tempfile::TempDir, JoinHandle<Vec<String>>) {
        let dir = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let file = write_binding(&dir, listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                requests.push(read_request(&mut stream));
                stream.write_all(&answer).unwrap();
            }
            listener.set_nonblocking(true).unwrap();
            assert!(listener.accept().is_err(), "a request was repeated");
            requests
        });
        (file, dir, served)
    }

    fn read_request(stream: &mut TcpStream) -> String {
        let mut request = Vec::new();
        loop {
            let mut chunk = [0u8; 4096];
            let n = stream.read(&mut chunk).unwrap();
            request.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8_lossy(&request);
            let whole = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                let length = head.lines().find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("content-length: ")?
                        .parse()
                        .ok()
                });
                body.len() >= length.unwrap_or(0)
            });
            if whole || n == 0 {
                return text.into_owned();
            }
        }
    }

    fn http_answer(status: &str, body: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    }

    fn result(result: Value) -> Vec<u8> {
        http_answer(
            "200 OK",
            &json!({"jsonrpc": "2.0", "id": 1, "result": result}).to_string(),
        )
    }

    fn success(content: Value) -> Vec<u8> {
        result(json!({"structuredContent": content, "isError": false}))
    }

    #[test]
    fn the_script_starts_the_helper_mode_with_the_same_arguments() {
        assert!(script(Path::new("/opt/it's/micold-daemon"))
            .ends_with("\nexec '/opt/it'\\''s/micold-daemon' agent-tools \"$@\"\n"));
        let dir = tempfile::tempdir().unwrap();
        install(dir.path(), Path::new("/opt/micold-daemon")).unwrap();
        assert!(std::fs::read_to_string(dir.path().join("micold"))
            .unwrap()
            .starts_with("#!/bin/sh\n"));
    }

    #[test]
    fn the_instructions_for_copilot_apply_to_every_file() {
        let data = tempfile::tempdir().unwrap();
        let dir = install_instructions(data.path()).unwrap();
        assert_eq!(dir, data.path().join("agent-instructions"));
        let file = dir.join(".github/instructions/micold.instructions.md");
        assert_eq!(
            std::fs::read_to_string(file).unwrap(),
            format!("---\napplyTo: \"**\"\n---\n\n{AGENT_TEXT}\n")
        );
    }

    #[test]
    fn a_call_posts_once_to_the_command_route_and_prints_the_result() {
        let content = json!({"text": "\u{fc}\n\"q\"", "big": "x".repeat(3 * 1024 * 1024)});
        let input = json!({"text": "it's $HOME\n\u{1f600}"});
        let (file, _dir, served) = server(vec![success(content.clone()), success(content.clone())]);
        let by_argument = run_with(&["call", "t", &input.to_string()], Some(&file), b"unread");
        let by_stdin = run_with(
            &["call", "t", "-"],
            Some(&file),
            input.to_string().as_bytes(),
        );
        let requests = served.join().unwrap();
        for (run, request) in [by_argument, by_stdin].iter().zip(&requests) {
            assert_eq!((run.status, run.err.as_str()), (0, ""));
            assert!(run.out.ends_with("}\n") && run.out.lines().count() == 1);
            assert_eq!(serde_json::from_str::<Value>(&run.out).unwrap(), content);
            let (head, body) = request.split_once("\r\n\r\n").unwrap();
            assert!(head.starts_with("POST /command HTTP/1.1\r\n"), "{head}");
            assert!(head.contains(&format!("Bearer {CREDENTIAL}")), "{head}");
            let body: Value = serde_json::from_str(body).unwrap();
            assert_eq!(body["method"], "tools/call");
            assert_eq!(body["params"], json!({"name": "t", "arguments": input}));
        }
    }

    #[test]
    fn a_list_and_a_description_come_from_the_offer() {
        let offer = json!({"tools": [
            {"name": "a", "description": "One. Two.", "inputSchema": {"type": "object"}},
            {"name": "permission_prompt", "description": "P.", "inputSchema": {}},
        ]});
        let (file, _dir, served) = server(vec![result(offer); 3]);
        let list = run_with(&["tools"], Some(&file), b"");
        assert_eq!(
            serde_json::from_str::<Value>(&list.out).unwrap(),
            json!({"tools": [{"name": "a", "description": "One."}]})
        );
        let one = run_with(&["tools", "a"], Some(&file), b"");
        assert_eq!(
            serde_json::from_str::<Value>(&one.out).unwrap(),
            json!({"name": "a", "description": "One. Two.", "inputSchema": {"type": "object"}})
        );
        assert_eq!((list.status, one.status), (0, 0));
        let none = run_with(&["tools", "b"], Some(&file), b"");
        assert_eq!(none.status, 1);
        assert_eq!(none.error()["message"], "unknown tool \"b\"");
        assert!(served.join().unwrap()[0].contains("tools/list"));
    }

    #[test]
    fn a_refusal_and_a_pending_request_go_to_standard_error() {
        let failed = |outcome: &str| {
            result(json!({"isError": true, "structuredContent": {"error": {
                "category": "needs_confirmation", "code": "needs_confirmation", "message": "m",
                "next": "n", "confirmation": {"outcome": outcome, "id": 7}}}}))
        };
        let (file, _dir, served) = server(vec![failed("no_window"), failed("pending")]);
        for status in [1, 3] {
            let run = run_with(&["call", "t"], Some(&file), b"");
            assert_eq!(run.status, status);
            assert_eq!(run.error()["confirmation"]["id"], 7);
        }
        served.join().unwrap();
    }

    /// Standard output that takes nothing: its reader is gone, or its disk is full.
    struct Failing(io::ErrorKind);
    impl Write for Failing {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(self.0.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(self.0.into())
        }
    }

    #[test]
    fn an_output_that_cannot_be_written_is_an_error_that_does_not_invite_a_repeat() {
        let (file, _dir, served) = server(vec![success(json!({})), result(json!({"tools": []}))]);
        for (args, made) in [
            (&["call", "t"][..], true),
            (&["tools"], false),
            (&["help"], false),
        ] {
            let args: Vec<OsString> = args.iter().map(OsString::from).collect();
            let mut err = Vec::new();
            let status = run(
                &args,
                Some(&file),
                &SHORT,
                &mut io::empty(),
                &mut Failing(io::ErrorKind::StorageFull),
                &mut err,
            );
            let err = String::from_utf8(err).unwrap();
            assert_eq!((status, err.lines().count()), (1, 1), "{args:?}: {err}");
            let error = &serde_json::from_str::<Value>(&err).unwrap()["error"];
            assert_eq!(error["code"], "output_not_written");
            let message = error["message"].as_str().unwrap();
            assert_eq!(
                message.starts_with("the call was made, but "),
                made,
                "{message}"
            );
            assert!(error["next"].as_str().unwrap().starts_with("do not repeat"));
        }
        served.join().unwrap();
    }

    #[test]
    fn a_closed_standard_output_ends_silently_with_the_calls_status() {
        let (file, _dir, served) = server(vec![success(json!({}))]);
        let args = ["call", "t"].map(OsString::from);
        let mut err = Vec::new();
        let status = run(
            &args,
            Some(&file),
            &SHORT,
            &mut io::empty(),
            &mut Failing(io::ErrorKind::BrokenPipe),
            &mut err,
        );
        assert_eq!((status, err.as_slice()), (0, &b""[..]));
        served.join().unwrap();
    }

    /// Standard output that notes when it was flushed.
    struct Noted(mpsc::Sender<&'static str>);
    impl Write for Noted {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            // Long enough for a connection closed before to be noticed.
            std::thread::sleep(Duration::from_millis(100));
            self.0.send("printed").unwrap();
            Ok(())
        }
    }

    #[test]
    fn the_connection_stays_open_until_the_output_is_flushed() {
        let dir = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let file = write_binding(&dir, listener.local_addr().unwrap());
        let (note, notes) = mpsc::channel();
        let closed = note.clone();
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            read_request(&mut stream);
            stream
                .write_all(&success(json!({"scheduled": true})))
                .unwrap();
            assert_eq!(stream.read(&mut [0u8; 1]).unwrap(), 0);
            closed.send("closed").unwrap();
        });
        let args = ["call", "t"].map(OsString::from);
        let status = run(
            &args,
            Some(&file),
            &SHORT,
            &mut io::empty(),
            &mut Noted(note),
            &mut io::sink(),
        );
        served.join().unwrap();
        assert_eq!(status, 0);
        assert_eq!(notes.iter().collect::<Vec<_>>(), ["printed", "closed"]);
    }

    // --- US4: where the command cannot work ---

    fn assert_not_connected(run: &Run) {
        assert_eq!(run.status, 1);
        let error = run.error();
        assert_eq!(error["code"], "not_connected", "{error}");
        let message = error["message"].as_str().unwrap();
        assert!(
            message.starts_with("this session is not connected to Micold's tools: "),
            "{message}"
        );
    }

    #[test]
    fn without_a_usable_binding_every_use_but_the_usage_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let (gone, broken) = (dir.path().join("gone"), dir.path().join("broken"));
        std::fs::write(&broken, "{\"mcpServers\": {\"other\": {}}}").unwrap();
        for binding in [None, Some(gone.as_path()), Some(broken.as_path())] {
            for args in [&["tools"][..], &["tools", "a"], &["call", "a"]] {
                assert_not_connected(&run_with(args, binding, b""));
            }
            for args in [&[][..], &["help"]] {
                let run = run_with(args, binding, b"");
                assert_eq!((run.status, run.out.as_str()), (0, USAGE));
                assert_eq!(run.err, "");
            }
        }
    }

    #[test]
    fn an_unreachable_server_or_a_refused_credential_is_not_connected() {
        let dir = tempfile::tempdir().unwrap();
        let addr = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap()
        };
        let file = write_binding(&dir, addr);
        assert_not_connected(&run_with(&["call", "a"], Some(&file), b""));
        let (file, _dir, served) = server(vec![http_answer("401 Unauthorized", ""); 2]);
        assert_not_connected(&run_with(&["tools"], Some(&file), b""));
        assert_not_connected(&run_with(&["call", "a"], Some(&file), b""));
        served.join().unwrap();
    }

    #[test]
    fn inputs_that_cannot_be_sent_are_input_errors_before_a_connection() {
        let long = format!("{{\"a\":\"{}\"}}", "x".repeat(MAX_REQUEST));
        for (args, stdin) in [
            (&["call", "a", "[]"][..], &b""[..]),
            (&["call", "a", "-"], b"{"),
            (&["call", "a", "-"], b"{\"a\": \"\xff\"}"),
            (&["call", "a", "-"], long.as_bytes()),
            (&["call", ""], b""),
            (&["nonsense"], b""),
        ] {
            let run = run_with(args, None, stdin);
            assert_eq!(run.status, 1);
            assert_eq!(run.error()["code"], "invalid_input", "{args:?}");
        }
        let (file, _dir, served) = server(vec![http_answer("413 Payload Too Large", "")]);
        let run = run_with(&["call", "a"], Some(&file), b"");
        assert_eq!(run.error()["code"], "invalid_input");
        served.join().unwrap();
    }

    /// A server that takes the request and then keeps silent, `after` it wrote `part` of an answer.
    fn silent(part: &'static [u8], close: bool) -> (PathBuf, tempfile::TempDir, JoinHandle<()>) {
        let dir = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let file = write_binding(&dir, listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            read_request(&mut stream);
            stream.write_all(part).unwrap();
            if !close {
                let _ = stream.read(&mut [0u8; 1]);
            }
        });
        (file, dir, served)
    }

    #[test]
    fn a_sent_call_without_a_complete_answer_has_an_unknown_outcome() {
        for (part, close) in [
            (&b""[..], false),
            (b"", true),
            (
                b"HTTP/1.1 200 OK\r\nContent-Length: 90\r\n\r\n{\"jsonrpc\"",
                true,
            ),
            (b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}", true),
            (b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\n{", true),
        ] {
            let (file, _dir, served) = silent(part, close);
            let run = run_with(&["call", "a"], Some(&file), b"");
            assert_eq!(run.status, 1);
            let error = run.error();
            assert_eq!(error["code"], "outcome_unknown", "{error}");
            served.join().unwrap();

            let (file, _dir, served) = silent(part, close);
            assert_not_connected(&run_with(&["tools"], Some(&file), b""));
            served.join().unwrap();
        }
    }

    #[test]
    fn the_limits_are_those_of_the_contract() {
        assert_eq!(LIMITS.connect, Duration::from_secs(5));
        assert_eq!(LIMITS.list, Duration::from_secs(5));
        assert_eq!(LIMITS.call, Duration::from_secs(120));
    }
}
