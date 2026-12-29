//! The pure part of the `micold` command (#3180, contracts/command.md): what its arguments mean,
//! the JSON-RPC request each of them becomes, and what an answer prints and exits with. The
//! process around it is the daemon's helper mode `agent-tools`.

use std::ffi::OsString;

use serde_json::{json, Value};

use super::errors::{tool_failure, OpError};
use super::tools::{unknown_tool, PROMPT_TOOL};

/// The command's name in a session's shell.
pub const COMMAND: &str = "micold";

/// The variable of a bound session that names its binding file.
pub const BINDING_VAR: &str = "MICOLD_TOOLS_BINDING";

/// The tool server's route for calls made by the command.
pub const ROUTE: &str = "/command";

/// The most bytes of one request, as over MCP.
pub const MAX_REQUEST: usize = 1024 * 1024;

/// What the command prints about itself.
pub const USAGE: &str = "\
micold calls Micold's tools from the shell: the same tools as your MCP server `micold`.

  micold tools                          list the tools
  micold tools <name>                   one tool's description and inputs
  micold call <name>                    call a tool without inputs
  micold call <name> '<JSON object>'    call it with these inputs
  micold call <name> - < file           the same, with the JSON object from a file

A success prints one JSON document on standard output. Anything else prints one on
standard error: {\"error\": {\"category\", \"code\", \"message\", \"next\"}}.

Exit status:
  0  success
  1  a refusal or an error
  3  the user can still answer: repeat the call with the confirmation_id it names

Example, the labels of the sessions and nothing else:
  micold call list_sessions | grep -o '\"label\":\"[^\"]*\"'
";

/// What the agent of a bound session is told at its start (contracts/command.md *Text for the
/// agent*).
pub const AGENT_TEXT: &str = "`micold` in your shell calls the same Micold tools as your MCP \
    server `micold`. Use it to filter, combine or repeat calls, so that only what you need enters \
    your context: `micold call list_sessions | grep -o \u{2026}`. For one small call the MCP tool is as \
    good. `micold tools` lists the tools, `micold tools <name>` shows one's inputs, `micold call \
    <name> '<JSON object>'` calls it; for long inputs use `micold call <name> - < file`. The \
    result is JSON. A refusal goes to standard error with exit status 1, a confirmation that is \
    still pending with 3.";

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// The usage text; needs no binding.
    Usage,
    /// Every tool, with a short description.
    List,
    /// One tool's description and inputs.
    Describe(String),
    /// Call a tool.
    Call { name: String, input: Input },
}

/// Where a call's inputs are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    None,
    /// The JSON text of the argument.
    Text(String),
    /// `-`: the JSON text is on standard input.
    Stdin,
}

/// How a command ended: one document, its stream and its exit status.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Success(Value),
    /// A refusal or an error of any kind: the `{"error": ...}` object.
    Failure(Value),
    /// The user can still answer the confirmation the call asked for.
    Pending(Value),
}

impl Outcome {
    /// The failure `error`, in the form the MCP call gives it.
    pub fn failure(error: &OpError) -> Self {
        Self::of_error(tool_failure(error)["structuredContent"].take())
    }

    fn of_error(document: Value) -> Self {
        match document["error"]["confirmation"]["outcome"].as_str() {
            Some("pending") => Self::Pending(document),
            _ => Self::Failure(document),
        }
    }

    /// The process's exit status. Not 2, which shells give for wrong usage.
    pub fn exit_status(&self) -> i32 {
        match self {
            Self::Success(_) => 0,
            Self::Failure(_) => 1,
            Self::Pending(_) => 3,
        }
    }

    /// Whether the document goes to standard output; standard error otherwise.
    pub fn is_success(&self) -> bool {
        matches!(self, Self::Success(_))
    }

    pub fn document(&self) -> &Value {
        match self {
            Self::Success(document) | Self::Failure(document) | Self::Pending(document) => document,
        }
    }

    /// The document on one line, with its line break.
    pub fn line(&self) -> String {
        format!("{}\n", self.document())
    }
}

/// Read the command's arguments.
pub fn parse_args(args: &[OsString]) -> Result<Request, OpError> {
    let args: Vec<&str> = args
        .iter()
        .map(|arg| {
            arg.to_str()
                .ok_or_else(|| OpError::invalid_input("an argument is not valid UTF-8"))
        })
        .collect::<Result<_, _>>()?;
    let named = |name: &str| match name.trim() {
        "" => Err(OpError::invalid_input("the tool name is empty")),
        _ => Ok(name.to_owned()),
    };
    match args[..] {
        [] | ["help" | "--help" | "-h"] => Ok(Request::Usage),
        ["tools"] => Ok(Request::List),
        ["tools", name] => named(name).map(Request::Describe),
        ["call", name] => Ok(Request::Call {
            name: named(name)?,
            input: Input::None,
        }),
        ["call", name, input] => Ok(Request::Call {
            name: named(name)?,
            input: match input {
                "-" => Input::Stdin,
                text => Input::Text(text.to_owned()),
            },
        }),
        _ => Err(OpError::invalid_input(
            "not a command line of micold: run `micold help`; the inputs of a call are one quoted \
             JSON object",
        )),
    }
}

/// The inputs of a call: exactly one JSON object.
pub fn parse_input(text: &str) -> Result<Value, OpError> {
    match serde_json::from_str(text) {
        Ok(input @ Value::Object(_)) => Ok(input),
        Ok(_) => Err(OpError::invalid_input("the inputs must be one JSON object")),
        Err(why) => Err(OpError::invalid_input(format!(
            "the inputs are not one JSON object: {why}"
        ))),
    }
}

/// The request that asks for the offered tools.
pub fn list_request() -> Vec<u8> {
    request("tools/list", json!({}))
}

/// The request that calls `name`.
pub fn call_request(name: &str, input: &Value) -> Result<Vec<u8>, OpError> {
    let body = request("tools/call", json!({"name": name, "arguments": input}));
    if body.len() > MAX_REQUEST {
        return Err(OpError::invalid_input(format!(
            "the call has {} bytes; at most {MAX_REQUEST} are accepted",
            body.len()
        )));
    }
    Ok(body)
}

fn request(method: &str, params: Value) -> Vec<u8> {
    json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
        .to_string()
        .into_bytes()
}

/// What the JSON-RPC `answer` to a call means; `None` when it is not an answer.
pub fn call_outcome(answer: &Value) -> Option<Outcome> {
    if let Some(error) = protocol_error(answer) {
        return Some(Outcome::failure(&error));
    }
    let content = answer["result"].get("structuredContent")?.clone();
    Some(if answer["result"]["isError"] == json!(true) {
        Outcome::of_error(content)
    } else {
        Outcome::Success(content)
    })
}

/// The error of an `answer` that refused the request itself, before any tool ran.
pub fn protocol_error(answer: &Value) -> Option<OpError> {
    let message = answer.get("error")?["message"].as_str()?;
    Some(OpError::service_error(format!(
        "the tool server refused the request: {message}"
    )))
}

/// The offered tools of a `tools/list` result, without the permission prompt tool.
fn offered(offer: &Value) -> Option<impl Iterator<Item = &Value>> {
    let tools = offer["tools"].as_array()?;
    Some(tools.iter().filter(|tool| tool["name"] != PROMPT_TOOL))
}

/// The list document of a `tools/list` result; `None` when it is not one.
pub fn list_document(offer: &Value) -> Option<Value> {
    let tools: Vec<Value> = offered(offer)?
        .map(|tool| {
            let description = tool["description"].as_str().unwrap_or_default();
            json!({"name": tool["name"], "description": first_sentence(description)})
        })
        .collect();
    Some(json!({ "tools": tools }))
}

/// The document of the tool `name` of a `tools/list` result; `None` when it is not one.
pub fn tool_document(offer: &Value, name: &str) -> Option<Result<Value, OpError>> {
    let tool = offered(offer)?.find(|tool| tool["name"] == name);
    Some(tool.ok_or_else(|| unknown_tool(name)).map(|tool| {
        json!({"name": name, "description": tool["description"], "inputSchema": tool["inputSchema"]})
    }))
}

/// `text` up to its first `.`, `!` or `?` that white space or the end follows, `e.g.` and `i.e.`
/// aside.
fn first_sentence(text: &str) -> &str {
    for (at, _) in text.match_indices(['.', '!', '?']) {
        let (before, after) = (&text[..at], &text[at + 1..]);
        let ends = after.chars().next().is_none_or(char::is_whitespace);
        if ends && !before.ends_with("e.g") && !before.ends_with("i.e") {
            return &text[..=at];
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::mcp::errors::{tool_success, ErrorCategory};
    use crate::platform::mcp::jsonrpc::{error, result};
    use crate::platform::mcp::tools::{list_result, list_result_with_prompt};

    fn parse(args: &[&str]) -> Result<Request, OpError> {
        parse_args(&args.iter().map(OsString::from).collect::<Vec<_>>())
    }

    #[test]
    fn every_line_of_the_contract_parses() {
        for args in [&[][..], &["help"], &["--help"], &["-h"]] {
            assert_eq!(parse(args).unwrap(), Request::Usage, "{args:?}");
        }
        assert_eq!(parse(&["tools"]).unwrap(), Request::List);
        assert_eq!(
            parse(&["tools", "whoami"]).unwrap(),
            Request::Describe("whoami".into())
        );
        let call = |input| Request::Call {
            name: "whoami".into(),
            input,
        };
        assert_eq!(parse(&["call", "whoami"]).unwrap(), call(Input::None));
        assert_eq!(parse(&["call", "whoami", "-"]).unwrap(), call(Input::Stdin));
        let text = "{\"text\": \"it's \\\"q\\\"\nä\"}";
        assert_eq!(
            parse(&["call", "whoami", text]).unwrap(),
            call(Input::Text(text.into()))
        );
    }

    #[test]
    fn anything_else_is_invalid_input() {
        for args in [
            &["list"][..],
            &["help", "tools"],
            &["tools", ""],
            &["tools", "a", "b"],
            &["call"],
            &["call", ""],
            &["call", " "],
            &["call", "", "{}"],
            &["call", "a", "{}", "{}"],
            &[""],
        ] {
            let error = parse(args).unwrap_err();
            assert_eq!(error.category, ErrorCategory::InvalidInput, "{args:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_argument_that_is_not_utf8_is_refused_not_changed() {
        use std::os::unix::ffi::OsStringExt;
        let args = [
            "call".into(),
            "a".into(),
            OsString::from_vec(vec![b'{', 0xff]),
        ];
        assert_eq!(
            parse_args(&args).unwrap_err().category,
            ErrorCategory::InvalidInput
        );
    }

    #[test]
    fn inputs_are_exactly_one_json_object() {
        assert_eq!(parse_input(" {\"a\": 1}\n").unwrap(), json!({"a": 1}));
        for text in ["", "[]", "1", "null", "{", "{} {}", "a=1"] {
            let error = parse_input(text).unwrap_err();
            assert_eq!(error.category, ErrorCategory::InvalidInput, "{text}");
        }
    }

    #[test]
    fn a_request_may_have_one_mebibyte_and_no_byte_more() {
        let empty = call_request("t", &json!({"a": ""})).unwrap().len();
        let filled = |n: usize| call_request("t", &json!({"a": "x".repeat(n)}));
        assert_eq!(filled(MAX_REQUEST - empty).unwrap().len(), MAX_REQUEST);
        let error = filled(MAX_REQUEST - empty + 1).unwrap_err();
        assert_eq!(error.category, ErrorCategory::InvalidInput);
    }

    #[test]
    fn an_answer_becomes_stream_and_exit_status() {
        let output = json!({"sessions": [{"name": "ä"}]});
        let success = call_outcome(&result(json!(1), tool_success(&output))).unwrap();
        assert_eq!(success, Outcome::Success(output));
        assert_eq!((success.exit_status(), success.is_success()), (0, true));

        let refused = OpError::refused_by_role("worker_stop", "no");
        let answer = result(json!(1), tool_failure(&refused));
        let failure = call_outcome(&answer).unwrap();
        assert_eq!(
            failure,
            Outcome::Failure(answer["result"]["structuredContent"].clone())
        );
        assert_eq!((failure.exit_status(), failure.is_success()), (1, false));

        let pending = call_outcome(&result(json!(1), tool_failure(&OpError::pending(7)))).unwrap();
        assert_eq!((pending.exit_status(), pending.is_success()), (3, false));
        assert_eq!(pending.document()["error"]["confirmation"]["id"], 7);

        for other in [
            OpError::declined(7),
            OpError::expired(7),
            OpError::no_window(),
        ] {
            let outcome = call_outcome(&result(json!(1), tool_failure(&other))).unwrap();
            assert_eq!(outcome.exit_status(), 1, "{other}");
        }
    }

    #[test]
    fn a_protocol_error_is_a_failure_and_no_answer_is_none() {
        let refused = call_outcome(&error(json!(1), -32602, "tools/call needs a tool name"));
        let refused = refused.unwrap();
        assert_eq!(refused.exit_status(), 1);
        assert_eq!(refused.document()["error"]["category"], "service_error");
        for broken in [json!({}), json!([]), json!({"result": {}}), Value::Null] {
            assert_eq!(call_outcome(&broken), None, "{broken}");
        }
    }

    #[test]
    fn a_document_is_one_line() {
        let outcome = Outcome::Success(json!({"text": "a\nb"}));
        assert_eq!(outcome.line(), "{\"text\":\"a\\nb\"}\n");
    }

    #[test]
    fn the_list_is_the_offer_in_order_without_the_prompt_tool() {
        let offer = list_result_with_prompt();
        let list = list_document(&offer).unwrap();
        let names = |value: &Value| -> Vec<String> {
            value["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["name"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(names(&list), names(&list_result()));
        for (short, full) in list["tools"]
            .as_array()
            .unwrap()
            .iter()
            .zip(offer["tools"].as_array().unwrap())
        {
            let (short, full) = (
                short["description"].as_str().unwrap(),
                full["description"].as_str().unwrap(),
            );
            assert!(full.starts_with(short), "{short}");
            assert!(short.ends_with(['.', '!', '?']), "{short}");
            assert!(
                !short.ends_with("e.g.") && !short.ends_with("i.e."),
                "{short}"
            );
            assert!(short.split_whitespace().count() > 1, "{short}");
        }
        assert_eq!(list_document(&json!({})), None);
    }

    #[test]
    fn a_first_sentence_ends_where_the_contract_says() {
        for (text, first) in [
            ("One. Two.", "One."),
            ("Is it? Yes.", "Is it?"),
            ("See a.b(c) now! Then", "See a.b(c) now!"),
            ("Any kind, e.g. this. Two.", "Any kind, e.g. this."),
            ("Same, i.e. that.\nTwo.", "Same, i.e. that."),
            ("No end", "No end"),
            ("Ends here.", "Ends here."),
        ] {
            assert_eq!(first_sentence(text), first);
        }
    }

    #[test]
    fn one_tool_has_its_full_description_and_inputs() {
        let offer = list_result();
        for tool in offer["tools"].as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            let document = tool_document(&offer, name).unwrap().unwrap();
            assert_eq!(
                document,
                json!({"name": name, "description": tool["description"],
                    "inputSchema": tool["inputSchema"]})
            );
        }
        for name in ["no_such_tool", "permission_prompt"] {
            let error = tool_document(&list_result_with_prompt(), name)
                .unwrap()
                .unwrap_err();
            assert_eq!(error.message, format!("unknown tool \"{name}\""));
            assert_eq!(error.category, ErrorCategory::InvalidInput);
        }
        assert_eq!(tool_document(&Value::Null, "whoami"), None);
    }

    #[test]
    fn the_usage_names_the_statuses_the_input_forms_and_a_filter() {
        for part in [
            "\n  0  ",
            "\n  1  ",
            "\n  3  ",
            "micold call <name> '<JSON object>'",
            "micold call <name> - < file",
            "micold call list_sessions | ",
            "micold tools <name>",
        ] {
            assert!(USAGE.contains(part), "{part}");
        }
        assert!(USAGE.ends_with('\n') && !USAGE.contains("<<"));
    }

    #[test]
    fn the_text_for_the_agent_is_short_and_says_how_to_start() {
        assert!(AGENT_TEXT.split_whitespace().count() <= 120);
        for part in [
            "`micold tools`",
            "`micold tools <name>`",
            "'<JSON object>'",
            "- < file",
        ] {
            assert!(AGENT_TEXT.contains(part), "{part}");
        }
        assert!(!AGENT_TEXT.contains('\n'));
    }
}
