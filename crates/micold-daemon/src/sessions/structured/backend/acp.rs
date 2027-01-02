//! The ACP backend: the generic Agent Client Protocol client (#2740 FR-003, FR-004), agent-neutral.
//!
//! Which agent runs, with which command, arguments, environment and home, is the provider's (the
//! spawn). This backend only speaks the protocol: it handshakes (`initialize`, then `session/new`
//! or, when the agent advertises `loadSession`, `session/load` of the session to resume), holds the
//! user's first message until the session exists, numbers its requests, suppresses the history a
//! load replays, and turns `session/update`s and the `session/prompt` answer into the same
//! stream-json-shaped events Claude's backend produces, so history, transcript and clients are
//! shared. Another ACP agent reuses it by passing its own [`AcpOptions`].
//!
//! **Unverified until T001**: the exchange is the ACP spec's and the hand-written fake agent's.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use micold_core::sessions::session::PermissionMode;
use micold_core::sessions::structured::acp::{
    advertised_controls, agent_capabilities, assistant_line, delta_line, encode_cancel,
    encode_error_reply, encode_initialize, encode_load_session, encode_new_session, encode_prompt,
    encode_set_config_option, encode_set_mode, encode_set_model, parse_incoming,
    parse_permission_request, parse_update, permission_call, permission_reply, result_line,
    session_id_of, stop_outcome, tool_result_line, tool_use_line, AdvertisedControls,
    AgentCapabilities, Incoming, PermissionVerdict, RpcError, ToolStatus, Update,
};
use micold_core::sessions::structured::attachment::ImageAttachment;
use micold_core::sessions::structured::model::ModelChoice;
use micold_core::sessions::structured::{parse_line, ControlOutcome, NoticeKind, StructuredEvent};

use super::{LineOutcome, PermissionAsk, StructuredBackend};

/// What differs per session and per agent.
#[derive(Debug, Clone)]
pub struct AcpOptions {
    /// The session's working directory, sent in `session/new` and `session/load`.
    pub cwd: String,
    /// The agent's own id of the conversation to resume.
    pub resume: Option<String>,
    /// Put a zero-width space before a prompt's leading `/`, so the agent does not run it as one of
    /// its slash commands.
    pub escape_leading_slash: bool,
}

/// `session/update` variants of the protocol that carry nothing to show yet.
const KNOWN_UNMAPPED: [&str; 5] = [
    "plan",
    "available_commands_update",
    "current_mode_update",
    "config_option_update",
    "session_info_update",
];

#[derive(Default)]
struct State {
    next_id: u64,
    init_id: Option<u64>,
    open_id: Option<u64>,
    /// The `session/prompt`s sent and not answered, oldest first: more than one is a steer.
    prompts: Vec<u64>,
    /// A steer was sent: say so with the agent's next line.
    steered: bool,
    caps: AgentCapabilities,
    /// What the session advertises the client may change.
    controls: AdvertisedControls,
    /// Setter requests in flight: our numeric id to the daemon's control request id.
    setters: HashMap<u64, String>,
    /// The agent was switched to a mode of its own that Micold's Default/Auto does not mean
    /// (Plan, Accept edits, Bypass): a way back must exist.
    mode_sent: bool,
    /// A `session/load` is in flight: its replayed updates are not appended.
    loading: bool,
    session: Option<String>,
    /// The user's message written before the session existed.
    pending: Option<String>,
    /// The handshake failed; the next message starts it again.
    failed: bool,
    /// The user interrupted the held message before the session existed: the handshake's answer
    /// ends the turn as cancelled instead of sending the prompt.
    cancelled: bool,
    text: String,
    thought: String,
    used: Option<u64>,
}

/// The ACP client of one agent process.
pub struct AcpBackend {
    options: AcpOptions,
    state: Mutex<State>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn notice(kind: NoticeKind, text: impl Into<String>) -> StructuredEvent {
    StructuredEvent::Notice {
        kind,
        text: text.into(),
    }
}

impl AcpBackend {
    pub fn new(options: AcpOptions) -> Self {
        Self {
            options,
            state: Mutex::new(State::default()),
        }
    }
}

/// Where an advertised mode is set.
enum ModeTarget {
    /// `session/set_mode` with this mode id.
    Mode(String),
    /// `session/set_config_option` with this option and value.
    Option(String, String),
}

impl State {
    /// The agent's own way to set `mode`: an advertised mode, else an advertised mode option. Auto
    /// and Default also match the other's names, since both mean Micold prompts.
    fn mode_target(&self, mode: PermissionMode) -> Option<ModeTarget> {
        let names: Vec<&str> = match mode {
            PermissionMode::Auto | PermissionMode::Default => {
                [mode_names(mode), mode_names(PermissionMode::Default)].concat()
            }
            _ => mode_names(mode).to_vec(),
        };
        let find = |ids: &[String]| {
            ids.iter()
                .find(|id| names.contains(&id.to_ascii_lowercase().as_str()))
                .cloned()
        };
        if let Some(mode_id) = find(&self.controls.modes) {
            return Some(ModeTarget::Mode(mode_id));
        }
        let (config, values) = self.controls.mode_option.clone()?;
        Some(ModeTarget::Option(config, find(&values)?))
    }

    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn start_new(&mut self, writes: &mut Vec<String>, cwd: &str) {
        let id = self.id();
        self.open_id = Some(id);
        writes.push(encode_new_session(id, cwd));
    }

    /// The handshake step after `initialize`: load the session to resume if the agent can, else a
    /// new one.
    fn open_session(&mut self, o: &AcpOptions, out: &mut LineOutcome) {
        match &o.resume {
            Some(resume) if self.caps.load_session => {
                let id = self.id();
                self.open_id = Some(id);
                self.loading = true;
                out.writes.push(encode_load_session(id, resume, &o.cwd));
            }
            Some(_) => {
                out.events.push(notice(
                    NoticeKind::Info,
                    "The agent cannot resume a session; started a new one.",
                ));
                self.start_new(&mut out.writes, &o.cwd);
            }
            None => self.start_new(&mut out.writes, &o.cwd),
        }
    }

    fn send_prompt(&mut self, o: &AcpOptions, text: &str) -> Option<String> {
        let session = self.session.clone()?;
        let id = self.id();
        // A message while a turn runs is a concurrent prompt: the agent steers (FR-005).
        self.steered |= !self.prompts.is_empty();
        self.prompts.push(id);
        Some(encode_prompt(id, &session, text, o.escape_leading_slash))
    }

    /// The handshake failed: say why, and end the turn the held message would have opened.
    fn fail(&mut self, kind: NoticeKind, text: String, out: &mut LineOutcome) {
        self.failed = true;
        self.loading = false;
        out.events.push(notice(kind, text));
        let session = self.session.clone().unwrap_or_default();
        if self.pending.take().is_some() {
            out.events
                .push(parse_line(&result_line("error", true, None, &session)));
        } else if self.take_cancelled() {
            out.events
                .push(parse_line(&result_line("cancelled", true, None, &session)));
        }
    }

    fn take_cancelled(&mut self) -> bool {
        std::mem::take(&mut self.cancelled)
    }

    fn flush_text(&mut self, out: &mut LineOutcome) {
        for (text, thinking) in [
            (std::mem::take(&mut self.thought), true),
            (std::mem::take(&mut self.text), false),
        ] {
            if !text.is_empty() {
                out.events
                    .push(parse_line(&assistant_line(&text, thinking)));
            }
        }
    }

    fn response(
        &mut self,
        o: &AcpOptions,
        id: u64,
        outcome: Result<serde_json::Value, RpcError>,
        out: &mut LineOutcome,
    ) {
        if self.init_id == Some(id) {
            self.init_id = None;
            match outcome {
                Ok(result) => {
                    self.caps = agent_capabilities(&result);
                    self.open_session(o, out);
                }
                Err(e) => self.fail(
                    NoticeKind::Info,
                    format!("The agent refused to start: {}", e.message),
                    out,
                ),
            }
        } else if self.open_id == Some(id) {
            self.open_id = None;
            match outcome {
                Ok(result) => {
                    let session = if self.loading {
                        o.resume.clone()
                    } else {
                        session_id_of(&result)
                    };
                    self.loading = false;
                    self.controls = advertised_controls(&result);
                    match session {
                        Some(session) => {
                            self.session = Some(session);
                            if let Some(text) = self.pending.take() {
                                out.writes.extend(self.send_prompt(o, &text));
                            } else if self.take_cancelled() {
                                out.events.push(parse_line(&result_line(
                                    "cancelled",
                                    true,
                                    None,
                                    self.session.as_deref().unwrap_or_default(),
                                )));
                            }
                        }
                        None => {
                            self.fail(NoticeKind::Info, "The agent opened no session.".into(), out)
                        }
                    }
                }
                Err(e) if self.loading && e.is_session_not_found() => {
                    self.loading = false;
                    out.events.push(notice(
                        NoticeKind::Info,
                        "The agent no longer has the earlier session; started a new one.",
                    ));
                    self.start_new(&mut out.writes, &o.cwd);
                }
                Err(e) if e.is_auth_required() => self.fail(
                    NoticeKind::AuthRequired,
                    "Sign-in needed for the agent.".into(),
                    out,
                ),
                Err(e) => self.fail(NoticeKind::Info, e.message, out),
            }
        } else if let Some(at) = self.prompts.iter().position(|p| *p == id) {
            self.prompts.remove(at);
            self.flush_text(out);
            let session = self.session.clone().unwrap_or_default();
            let used = self.used;
            match outcome {
                // A prompt the agent cancelled because a newer one steered it ends no turn.
                Ok(result)
                    if !self.prompts.is_empty()
                        && result["stopReason"].as_str() == Some("cancelled") => {}
                Ok(result) => {
                    let stop = stop_outcome(result["stopReason"].as_str().unwrap_or("end_turn"));
                    out.events
                        .extend(stop.notice.map(|n| notice(NoticeKind::Info, n)));
                    out.events.push(parse_line(&result_line(
                        &stop.subtype,
                        stop.is_error,
                        used,
                        &session,
                    )));
                }
                Err(e) => {
                    let kind = if e.is_auth_required() {
                        NoticeKind::AuthRequired
                    } else {
                        NoticeKind::Info
                    };
                    out.events.push(notice(kind, e.message));
                    out.events
                        .push(parse_line(&result_line("error", true, used, &session)));
                }
            }
        } else if let Some(request_id) = self.setters.remove(&id) {
            // A setter's answer is the control response its request waits for.
            let outcome = match outcome {
                Ok(_) => ControlOutcome::Success("null".into()),
                Err(e) => ControlOutcome::Error {
                    message: e.message,
                    code: None,
                },
            };
            out.events.push(StructuredEvent::ControlResponse {
                request_id,
                outcome,
                raw: String::new(),
            });
        }
        // Any other answer (a cancel) has nothing to show.
    }

    /// A setter request: numbered, and remembered so its answer reaches `request_id`.
    fn setter(
        &mut self,
        request_id: &str,
        build: impl FnOnce(u64, &str) -> String,
    ) -> Option<String> {
        let session = self.session.clone()?;
        let id = self.id();
        self.setters.insert(id, request_id.to_string());
        Some(build(id, &session))
    }

    fn update(&mut self, update: Update, out: &mut LineOutcome) {
        match update {
            Update::Text(text) => {
                out.events.push(parse_line(&delta_line(&text, false)));
                self.text.push_str(&text);
            }
            Update::Thought(text) => {
                out.events.push(parse_line(&delta_line(&text, true)));
                self.thought.push_str(&text);
            }
            // The daemon already holds the user's side of the transcript.
            Update::UserText(_) => {}
            Update::ToolCall {
                id, title, input, ..
            } => {
                self.flush_text(out);
                out.events
                    .push(parse_line(&tool_use_line(&id, &title, &input)));
            }
            Update::ToolUpdate {
                id,
                status,
                content,
            } => match status {
                ToolStatus::Completed | ToolStatus::Failed => out.events.push(parse_line(
                    &tool_result_line(&id, &content, status == ToolStatus::Failed),
                )),
                ToolStatus::Pending | ToolStatus::InProgress => {}
            },
            Update::Usage { used } => self.used = Some(used),
            // Variants the protocol defines but nothing maps yet (M2: modes, commands): agents
            // send them at every session start, so they are not transcript rows.
            Update::Other(name) if KNOWN_UNMAPPED.contains(&name.as_str()) => {}
            Update::Other(name) => out
                .events
                .push(notice(NoticeKind::Info, format!("agent update: {name}"))),
        }
    }
}

impl StructuredBackend for AcpBackend {
    /// ACP is request/response: [`Self::on_line`] is the decoder. This stateless view types only
    /// what needs no state.
    fn decode_line(&self, line: &str) -> StructuredEvent {
        match parse_incoming(line) {
            Incoming::Unreadable(text) => StructuredEvent::Unreadable { text },
            _ => StructuredEvent::Unrecognised {
                raw: line.to_string(),
            },
        }
    }

    fn on_line(&self, line: &str) -> LineOutcome {
        let mut out = LineOutcome::default();
        let mut state = lock(&self.state);
        if std::mem::take(&mut state.steered) {
            out.events.push(notice(
                NoticeKind::Steered,
                "Sent to the agent while it was working; it steers its turn.",
            ));
        }
        match parse_incoming(line) {
            Incoming::Unreadable(text) => out.events.push(StructuredEvent::Unreadable { text }),
            Incoming::Unrecognised => out.events.push(StructuredEvent::Unrecognised {
                raw: line.to_string(),
            }),
            Incoming::Response { id, outcome } => {
                state.response(&self.options, id, outcome, &mut out);
            }
            Incoming::Notification { method, params } if method == "session/update" => {
                // A load replays the whole history first: the daemon already holds it.
                if !state.loading {
                    match parse_update(&params) {
                        Some(update) => state.update(update, &mut out),
                        None => out.events.push(StructuredEvent::Unrecognised {
                            raw: line.to_string(),
                        }),
                    }
                }
            }
            Incoming::Notification { .. } => out.events.push(StructuredEvent::Unrecognised {
                raw: line.to_string(),
            }),
            Incoming::Request { id, method, params } if method == "session/request_permission" => {
                match parse_permission_request(&params) {
                    Some(request) => out.asks.push(PermissionAsk {
                        call: permission_call(&request),
                        options: request.options,
                        rpc_id: id,
                    }),
                    // Nothing to show the user: refuse it, never allow it.
                    None => {
                        out.writes
                            .push(permission_reply(&id, &[], PermissionVerdict::Cancelled))
                    }
                }
            }
            Incoming::Request { id, method, .. } => {
                out.writes.push(encode_error_reply(&id, &method));
            }
        }
        out
    }

    fn provider_session_id(&self) -> Option<String> {
        lock(&self.state).session.clone()
    }

    /// The prompt when the session exists; otherwise the message is held and the handshake (restarted
    /// after a failed one) writes it once the session opens. Pictures are not sent yet.
    fn carries_pictures(&self) -> bool {
        false
    }

    fn encode_user_message(
        &self,
        text: &str,
        _images: &[ImageAttachment],
        _uuid: uuid::Uuid,
    ) -> String {
        let mut state = lock(&self.state);
        if let Some(line) = state.send_prompt(&self.options, text) {
            return line;
        }
        state.pending = Some(text.to_string());
        if !std::mem::take(&mut state.failed) {
            return String::new();
        }
        let id = state.id();
        state.init_id = Some(id);
        encode_initialize(id)
    }

    /// `session/cancel` once the session exists. Before that, the held message is dropped and the
    /// handshake's answer ends the turn as cancelled, so the prompt never runs.
    fn encode_interrupt(&self, _request_id: &str) -> String {
        let mut state = lock(&self.state);
        match state.session.as_deref() {
            Some(session) => encode_cancel(session),
            None => {
                if state.pending.take().is_some() {
                    state.cancelled = true;
                }
                String::new()
            }
        }
    }

    fn encode_initialize(&self, _request_id: &str) -> Option<String> {
        let mut state = lock(&self.state);
        let id = state.id();
        state.init_id = Some(id);
        Some(encode_initialize(id))
    }

    /// Only the unstable `session/set_model`, and only for a model the session advertised.
    fn encode_set_model(&self, request_id: &str, choice: &ModelChoice) -> Option<String> {
        let mut state = lock(&self.state);
        let model = choice.cli_value();
        if !state.controls.models.iter().any(|m| m == model) {
            return None;
        }
        state.setter(request_id, |id, session| {
            encode_set_model(id, session, model)
        })
    }

    /// ACP has no effort setter.
    fn encode_apply_effort(
        &self,
        _request_id: &str,
        _level: Option<&micold_core::sessions::structured::effort::EffortLevel>,
    ) -> Option<String> {
        None
    }

    /// `session/set_mode` for an advertised mode, else `session/set_config_option` for an advertised
    /// mode option; else `None` and the mode is Micold's alone ([`Self::mode_refusal`] says when
    /// that is not allowed).
    fn encode_set_mode(&self, request_id: &str, mode: PermissionMode) -> Option<String> {
        let mut state = lock(&self.state);
        let target = state.mode_target(mode)?;
        let line = match target {
            ModeTarget::Mode(mode_id) => state.setter(request_id, |id, session| {
                encode_set_mode(id, session, &mode_id)
            }),
            ModeTarget::Option(config, value) => state.setter(request_id, |id, session| {
                encode_set_config_option(id, session, &config, &value)
            }),
        };
        if line.is_some() {
            state.mode_sent = !matches!(mode, PermissionMode::Default | PermissionMode::Auto);
        }
        line
    }

    /// Plan and Accept edits exist only if the agent advertised them (FR-007), and once the session
    /// is open; Default and Auto, when the agent was switched to a mode of its own, need the way
    /// back to be advertised, or the agent would keep that mode while Micold shows another.
    fn mode_refusal(&self, mode: PermissionMode) -> Option<String> {
        let state = lock(&self.state);
        let offered = state.mode_target(mode).is_some();
        match mode {
            PermissionMode::Plan | PermissionMode::AcceptEdits if !offered => {
                Some("Antigravity does not offer this mode.".to_string())
            }
            PermissionMode::Plan | PermissionMode::AcceptEdits if state.session.is_none() => {
                Some("Antigravity is still starting; try again in a moment.".to_string())
            }
            PermissionMode::Default | PermissionMode::Auto if state.mode_sent && !offered => {
                Some("Antigravity did not advertise a mode to switch back to.".to_string())
            }
            _ => None,
        }
    }

    fn answers_prompts_on_cancel(&self) -> bool {
        true
    }

    fn encode_permission_reply(&self, ask: &PermissionAsk, verdict: PermissionVerdict) -> String {
        permission_reply(&ask.rpc_id, &ask.options, verdict)
    }

    fn handshake_open(&self) -> bool {
        lock(&self.state).session.is_none()
    }
}

/// The names (lower case) an agent may give its mode for `mode`. Unverified until T001.
fn mode_names(mode: PermissionMode) -> &'static [&'static str] {
    match mode {
        PermissionMode::Default => &["default", "ask"],
        PermissionMode::AcceptEdits => &["acceptedits", "accept_edits", "accept-edits"],
        PermissionMode::Plan => &["plan"],
        PermissionMode::Bypass => &["bypass", "bypasspermissions", "yolo"],
        PermissionMode::Auto => &["auto"],
    }
}
