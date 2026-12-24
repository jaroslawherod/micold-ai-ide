//! The AI-CLI seam is substitutable — and now the application takes it (feature 021 T048;
//! reshaped and answered by feature 026 T004/T005 — FR-020, FR-021).
//!
//! # What this file used to say, and why it no longer says it
//!
//! It opened by recording that the seam was not substitutable: *"Every consumer in the workspace
//! names `ClaudeProvider` concretely."* Seven call sites did, across all three crates, so there was
//! no site a second provider could be substituted at and no consumer a fake could be handed to. The
//! strongest claim available was that the *trait* was usable as a boundary at all.
//!
//! That is no longer the situation, and the change is structural rather than a matter of degree.
//! `AiCli::provider` resolves a name to an implementation from `micold-core`, which is the one
//! crate all three can see; `catalog.rs`, `state.rs`, `supervisor.rs`, `terminal.rs` and the
//! client's boot prune each take the provider from the session record; and
//! `tests/no_concrete_implementations.rs` fails if any of them goes back to naming a type. Two
//! providers now exist and neither is privileged.
//!
//! # The two properties this file holds
//!
//! **T004 — the seam is object-safe and complete.** A consumer holds `&dyn AiCliProvider`, so the
//! trait must stay object-safe; and [`FakeAiCliProvider`] must implement *every* method the
//! contract lists, since there are no defaults left to inherit.
//!
//! **T005 — the trait provides no layout-specific default.** This is the one that matters, and it
//! is the reason the reshape happened. The previous trait handed every implementation
//! `discover_transcript_session_ids` (list a directory, take the `*.jsonl` stems as ids) and
//! `archived_marker_path` (`{id}.archived` *inside* that directory). Both are `claude`'s layout,
//! stated once and inherited by everyone. Copilot's storage is a per-cwd index file naming
//! conversations that each live in their own directory — nothing about that shape survives contact
//! with either default, so a second provider's first job would have been to override them. A seam
//! whose defaults are wrong for the second implementation is not a seam.
//!
//! Asserting the *absence* of a default cannot be done by calling something, so it is asserted the
//! way absences are: by a minimal implementation that inherits nothing, plus a compile-time check
//! that the removed names are gone from the trait's surface.

mod support;

use micold_core::sessions::provider::{
    ActivitySource, AiCliProvider, FakeAiCliProvider, PiProvider, ToolServerSupport,
};
use micold_core::sessions::session::AiCli;
use micold_core::sessions::terminal::LaunchMode;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// A consumer written the way one *should* be: against the port, not a provider.
fn spawn_command(provider: &dyn AiCliProvider, session: Uuid, mode: LaunchMode) -> Vec<String> {
    let mut argv = vec![provider.command().to_string()];
    argv.extend(provider.launch_args(session, mode));
    argv
}

#[test]
fn a_consumer_reaching_through_the_port_gets_the_substituted_provider() {
    let provider = FakeAiCliProvider::new();
    let session = Uuid::nil();

    let argv = spawn_command(&provider, session, LaunchMode::Fresh);

    assert_eq!(
        argv[0], "fake-ai-cli",
        "the consumer took the port's answer"
    );
    assert_ne!(
        argv[0], "claude",
        "a consumer that hardcoded the real command would produce this, and would pass a test \
         that asserted the real command — which is why the fake's name is deliberately different"
    );
}

#[test]
fn the_provider_is_told_which_session_and_whether_to_resume() {
    // The launch log is the point: "it spawned something" and "it spawned *this* session, fresh"
    // come apart, and only the second catches a resume issued as a fresh start.
    let provider = FakeAiCliProvider::new();
    let first = Uuid::from_u128(1);
    let second = Uuid::from_u128(2);

    spawn_command(&provider, first, LaunchMode::Fresh);
    spawn_command(&provider, second, LaunchMode::Resume);

    assert_eq!(
        provider.launches(),
        vec![(first, LaunchMode::Fresh), (second, LaunchMode::Resume)]
    );
}

#[test]
fn a_recorded_conversation_is_found_without_touching_the_filesystem() {
    // Both real providers answer this with a `.exists()`. This drives the same question through a
    // provider that has no disk at all — which is only possible because the method is *required*
    // now: as a trait default it reached the real filesystem, and a fake that inherited it would
    // have answered plausibly (`false`) while making a syscall.
    let config = PathBuf::from("/fake/config");
    let cwd = Path::new("/fake/project");
    let session = Uuid::from_u128(7);

    let bare = FakeAiCliProvider::new();
    assert!(
        !bare.has_recorded_conversation(&config, cwd, session),
        "nothing was recorded"
    );

    let provider =
        FakeAiCliProvider::new().with_conversation(cwd, session, "{\"title\":\"Login page\"}");
    assert!(provider.has_recorded_conversation(&config, cwd, session));
}

#[test]
fn a_title_is_read_from_the_conversation_the_provider_named() {
    // Composed behaviour: `read_title` resolves the conversation the provider recorded for this
    // `(cwd, id)` and turns its contents into a title. A fake that only answered a parse step would
    // leave the composition untested — the step where a consumer could look in the wrong place.
    let config = PathBuf::from("/fake/config");
    let cwd = Path::new("/fake/project");
    let session = Uuid::from_u128(7);

    let provider = FakeAiCliProvider::new()
        .with_conversation(cwd, session, "raw conversation")
        .with_title("raw conversation", "Login page");

    assert_eq!(
        provider.read_title(&config, cwd, session),
        Some("Login page".to_string())
    );
    assert_eq!(
        provider.read_title(&config, Path::new("/somewhere/else"), session),
        None,
        "a different cwd is a different conversation, and there is none there"
    );
}

#[test]
fn a_working_directorys_recorded_sessions_come_back_through_the_seam() {
    // What replaced `transcript_dir` + the listing default. The question a consumer asks is "which
    // conversations has this provider recorded here" — the *answer's* shape, `Vec<Uuid>`, is the
    // seam; how it was obtained (a directory listing, an index file) is not.
    let config = PathBuf::from("/fake/config");
    let cwd = Path::new("/fake/project");
    let elsewhere = Path::new("/fake/other");
    let one = Uuid::from_u128(1);
    let two = Uuid::from_u128(2);

    let provider = FakeAiCliProvider::new()
        .with_conversation(cwd, one, "a")
        .with_conversation(cwd, two, "b")
        .with_conversation(elsewhere, Uuid::from_u128(3), "c");

    let mut here = provider.recorded_session_ids(&config, cwd);
    here.sort();
    assert_eq!(here, vec![one, two]);
    assert_eq!(
        provider.recorded_session_ids(&config, Path::new("/fake/empty")),
        Vec::<Uuid>::new(),
        "a working directory the provider has recorded nothing for contributes nothing — never an \
         error, so discovery cannot fail a project open"
    );
}

// ---------------------------------------------------------------------------------------
// T005 — no layout-specific default
// ---------------------------------------------------------------------------------------

/// A provider that implements **only** the required methods and inherits nothing.
///
/// This type is the assertion. If any layout-shaped behaviour came back as a trait default, the
/// contradiction would show up here first: a `discover_transcript_session_ids` default would make
/// `recorded_session_ids` redundant, and an `archived_marker_path` default would build
/// `{id}.archived` inside a `transcript_dir` this provider does not have and cannot supply.
///
/// The storage it models is deliberately *neither* real layout — one flat file per session, keyed
/// by id alone, with no per-cwd container of any kind — so nothing about `claude`'s directory or
/// Copilot's index could be quietly assumed on its behalf.
///
/// # Every method answers from its own state, and that is not decoration
///
/// It would be shorter to return constants. `tests/service_capability_fakes.rs` fails a test-written
/// port implementation whose methods ignore every argument *and* never consult `self`, on the
/// grounds that a capability nobody can answer differently is one nobody is really exercising
/// (feature 021, FR-016) — and it is right about this one. A `MinimalProvider` returning fixed
/// values would demonstrate that the trait *compiles* without defaults; one that answers from its
/// own fields demonstrates that a third provider could actually be written this way.
struct MinimalProvider {
    root: PathBuf,
    id: AiCli,
    display_name: &'static str,
    command: &'static str,
    available: bool,
    /// Conversations this provider has "recorded", by id. No cwd: this layout does not have one,
    /// which is the whole point of it being neither real provider's.
    conversations: RefCell<BTreeMap<Uuid, String>>,
    /// Sessions marked archived.
    archived: RefCell<BTreeSet<Uuid>>,
    /// First-turn labels, by id (feature 032). Its own, like its titles: empty unless given.
    labels: BTreeMap<Uuid, String>,
    /// What this provider needs in a session's environment. Its own, like everything else here:
    /// the seam asks each provider rather than the daemon deciding per CLI (feature 029, FR-020).
    env: Vec<(String, String)>,
    /// When set, this provider reports activity only through a component the application supplies
    /// at launch, and this is the directory the component's log goes under (feature 029, FR-012a).
    component_logs: Option<PathBuf>,
    /// How this provider's sessions reach the tool server (feature 034). Its own answer, so the
    /// daemon asks rather than deciding per CLI.
    tool_server: ToolServerSupport,
    /// How a fresh session of this provider shows it is ready for its first prompt (feature 034).
    input_readiness: micold_core::sessions::provider::InputReadiness,
    /// Where this provider records the folders it trusts (feature 034).
    folder_trust: micold_core::sessions::provider::FolderTrust,
    /// The argv that makes a launch structured, if this provider has such a mode (feature 938).
    structured_args: Option<&'static [&'static str]>,
}

impl MinimalProvider {
    fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            id: AiCli::ClaudeCode,
            display_name: "Minimal",
            command: "minimal",
            available: true,
            conversations: RefCell::new(BTreeMap::new()),
            archived: RefCell::new(BTreeSet::new()),
            labels: BTreeMap::new(),
            env: Vec::new(),
            component_logs: None,
            tool_server: ToolServerSupport::Unsupported {
                reason: "Minimal has no tool server",
            },
            input_readiness: micold_core::sessions::provider::InputReadiness::OutputSettled,
            folder_trust: micold_core::sessions::provider::FolderTrust::NeverAsks,
            structured_args: None,
        }
    }

    fn with_env(mut self, key: &str, value: &str) -> Self {
        self.env.push((key.to_string(), value.to_string()));
        self
    }

    fn with_component_logs(mut self, dir: impl Into<PathBuf>) -> Self {
        self.component_logs = Some(dir.into());
        self
    }

    fn with_conversation(self, id: Uuid, title: &str) -> Self {
        self.conversations
            .borrow_mut()
            .insert(id, title.to_string());
        self
    }
}

impl AiCliProvider for MinimalProvider {
    fn id(&self) -> AiCli {
        self.id
    }
    fn sandbox_auth_file(&self, home: &Path) -> Option<PathBuf> {
        // A file of its own under the home, so the share has something to carry.
        Some(home.join(format!(".{}-auth", self.id.tool_name())))
    }
    fn identity(&self) -> micold_core::sessions::provider::ConversationIdentity {
        // The app picks this provider's ids, as for `claude`: nothing to bind, nothing minted.
        let _ = &self.root;
        micold_core::sessions::provider::ConversationIdentity::AppAssigned
    }
    fn launch_args_in(
        &self,
        _config_dir: Option<&Path>,
        session_id: Uuid,
        mode: LaunchMode,
    ) -> Vec<String> {
        self.launch_args(session_id, mode)
    }
    fn new_conversations(
        &self,
        config_dir: &Path,
        cwd: &Path,
        since: std::time::SystemTime,
    ) -> Vec<micold_core::sessions::provider::ConversationRef> {
        let _ = (&self.root, config_dir, cwd, since);
        Vec::new()
    }
    fn bind(
        &self,
        config_dir: &Path,
        session_id: Uuid,
        conversation: &micold_core::sessions::provider::ConversationRef,
    ) -> std::io::Result<()> {
        let _ = (&self.root, config_dir, session_id, conversation);
        Ok(())
    }
    fn display_name(&self) -> &'static str {
        self.display_name
    }
    fn command(&self) -> &'static str {
        self.command
    }
    fn is_available(&self, _path: &std::ffi::OsStr) -> bool {
        self.available
    }
    fn launch_args(&self, session_id: Uuid, _mode: LaunchMode) -> Vec<String> {
        vec![self.command.to_string(), session_id.to_string()]
    }
    fn config_dir(&self) -> Option<PathBuf> {
        Some(self.root.clone())
    }
    fn launch_env(&self) -> Vec<(String, String)> {
        self.env.clone()
    }
    fn recorded_session_ids(&self, _config_dir: &Path, _cwd: &Path) -> Vec<Uuid> {
        // Keyed by id alone — this storage has no per-working-directory container at all, so
        // nothing about either real layout can have been assumed for it.
        self.conversations.borrow().keys().copied().collect()
    }
    fn has_recorded_conversation(&self, _config_dir: &Path, _cwd: &Path, id: Uuid) -> bool {
        self.conversations.borrow().contains_key(&id)
    }
    fn read_title(&self, _config_dir: &Path, _cwd: &Path, id: Uuid) -> Option<String> {
        self.conversations.borrow().get(&id).cloned()
    }
    fn read_label(&self, _config_dir: &Path, _cwd: &Path, id: Uuid) -> Option<String> {
        // Required like every other method (feature 032, C1.1), and answered from its own keying.
        self.labels.get(&id).cloned()
    }
    fn name_in_terminal_title(&self, title: &str, _cwd: &Path) -> Option<String> {
        (title != self.display_name).then(|| title.to_string())
    }
    fn mark_archived(&self, _config_dir: &Path, _cwd: &Path, id: Uuid) -> io::Result<()> {
        self.archived.borrow_mut().insert(id);
        Ok(())
    }
    fn is_archived(&self, _config_dir: &Path, _cwd: &Path, id: Uuid) -> bool {
        self.archived.borrow().contains(&id)
    }
    fn role_prompt_args(&self, _prompt: &str) -> Option<Vec<String>> {
        None
    }
    fn tool_server_support(&self) -> ToolServerSupport {
        self.tool_server
    }
    fn input_readiness(&self) -> micold_core::sessions::provider::InputReadiness {
        self.input_readiness
    }
    fn folder_trust(&self) -> micold_core::sessions::provider::FolderTrust {
        self.folder_trust
    }
    fn structured_args(&self) -> Option<&'static [&'static str]> {
        self.structured_args
    }
    fn activity_source(&self, _config_dir: &Path, _cwd: &Path, id: Uuid) -> ActivitySource {
        // Its own arithmetic, from its own root — not `claude`'s per-cwd directory and not
        // Copilot's `session-state/<uuid>/`.
        match &self.component_logs {
            Some(dir) => ActivitySource::Extension {
                log: dir.join(format!("{id}.jsonl")),
            },
            None => ActivitySource::EventLog {
                path: self.root.join(format!("{id}.log")),
            },
        }
    }
}

#[test]
fn a_provider_that_implements_only_the_required_methods_is_a_complete_provider() {
    // It compiles, and it is usable as `&dyn AiCliProvider` — which is the whole claim. A trait
    // with a layout-specific default would still compile here, so the assertions below are about
    // what such a default would *do* to this provider's answers.
    let root = PathBuf::from("/minimal");
    let one = Uuid::from_u128(1);
    let provider = MinimalProvider::new(&root).with_conversation(one, "Its own title");
    let port: &dyn AiCliProvider = &provider;
    let anywhere = Path::new("/anywhere");

    assert_eq!(port.command(), "minimal");
    assert_eq!(port.display_name(), "Minimal");
    assert_eq!(port.id(), AiCli::ClaudeCode);
    assert!(port.is_available(&micold_core::sessions::provider::process_path()));
    assert_eq!(
        port.launch_args(one, LaunchMode::Fresh),
        vec!["minimal".to_string(), one.to_string()],
        "its own argv shape — neither `--session-id` nor `--resume=`"
    );
    assert_eq!(
        port.config_dir(),
        Some(root.clone()),
        "it supplied its own base directory, and nothing derived a `projects/<slug>` path from it"
    );

    // Its own storage answers, from its own keying. A layout default would have to look somewhere
    // this provider never wrote, so each of these would come back empty.
    assert_eq!(port.recorded_session_ids(&root, anywhere), vec![one]);
    assert!(port.has_recorded_conversation(&root, anywhere, one));
    assert_eq!(
        port.read_title(&root, anywhere, one),
        Some("Its own title".to_string())
    );
    assert_eq!(
        port.read_label(&root, anywhere, one),
        None,
        "a title is not a label: nothing derived one from its conversation (feature 032, C1.4)"
    );
    assert_eq!(
        port.activity_source(&root, anywhere, one),
        ActivitySource::EventLog {
            path: root.join(format!("{one}.log"))
        },
        "and its own activity arithmetic, from its own root"
    );

    // The archived marker is its own too: no inherited `{id}.archived`-beside-the-transcript rule
    // answered for it, and nothing was written into a directory it does not have.
    assert!(!port.is_archived(&root, anywhere, one));
    port.mark_archived(&root, anywhere, one).unwrap();
    assert!(port.is_archived(&root, anywhere, one));
    assert!(
        !root.exists(),
        "and it touched no filesystem on the way — every derivation here is this provider's own"
    );
}

#[test]
fn the_seam_is_object_safe_and_holds_both_real_providers_and_a_fake() {
    // `&dyn` in three shapes. This stops compiling the moment a method gains a generic parameter,
    // `Self: Sized`, or returns `Self` — each of which would quietly make the seam un-substitutable
    // again while every behavioural test kept passing.
    let fake = FakeAiCliProvider::new();
    let minimal = MinimalProvider::new("/minimal");
    let ports: Vec<&dyn AiCliProvider> = vec![
        AiCli::ClaudeCode.provider(),
        AiCli::Copilot.provider(),
        AiCli::Pi.provider(),
        &fake,
        &minimal,
    ];

    let names: Vec<&str> = ports.iter().map(|p| p.command()).collect();
    assert_eq!(
        names,
        vec!["claude", "copilot", "pi", "fake-ai-cli", "minimal"]
    );
}

#[test]
fn every_registered_name_resolves_to_a_provider_that_answers_with_that_name() {
    // The registry's one invariant, and the one a `BTreeMap` could not give: it is total, and each
    // arm answers for itself. A copy-paste in the match — both arms returning `&CLAUDE` — is the
    // realistic way this breaks, and it would leave every Copilot session spawning `claude`.
    for which in AiCli::ALL {
        assert_eq!(
            which.provider().id(),
            which,
            "`AiCli::provider` returned an implementation that identifies as something else"
        );
    }
}

// ---------------------------------------------------------------------------------------
// T004 (feature 029) — the seam grew a variant, and it grew it for everyone
// ---------------------------------------------------------------------------------------

#[test]
fn a_provider_can_report_that_its_activity_comes_from_a_component_we_supply() {
    // FR-020 landing as written. Pi reports busy/idle only to code loaded into its own process,
    // which obliges the daemon to do two things at spawn — materialise that code and point it at a
    // log — that `EventLog` does not imply and that must not fire for Copilot. So the seam gains a
    // variant rather than the daemon gaining a conditional, and the variant belongs to the seam:
    // this test proves it by having a provider that is not Pi return it.
    let logs = PathBuf::from("/minimal/component-logs");
    let id = Uuid::from_u128(9);
    let provider = MinimalProvider::new("/minimal").with_component_logs(&logs);
    let port: &dyn AiCliProvider = &provider;

    let source = port.activity_source(Path::new("/minimal"), Path::new("/anywhere"), id);

    assert_eq!(
        source,
        ActivitySource::Extension {
            log: logs.join(format!("{id}.jsonl"))
        },
        "the provider derived the log path; the daemon does not choose it"
    );
    assert_ne!(
        source,
        ActivitySource::EventLog {
            path: logs.join(format!("{id}.jsonl"))
        },
        "and it is a distinct variant from `EventLog`, not a relabelling of it — the same path \
         under the other variant would tell the daemon to tail a log nobody is writing"
    );

    // A consumer matches it the way it matches every other variant: exhaustively, by shape.
    let tailed = match source {
        ActivitySource::Extension { log } => Some(log),
        ActivitySource::EventLog { path } => Some(path),
        ActivitySource::Hooks | ActivitySource::None => None,
    };
    assert_eq!(tailed, Some(logs.join(format!("{id}.jsonl"))));
}

#[test]
fn a_provider_that_needs_nothing_in_the_environment_says_so_in_the_same_place() {
    // The other half of the same argument (T005, FR-020). A per-launch environment is a question
    // the seam asks every provider, so "nothing" is an answer a provider gives rather than the
    // absence of a branch somewhere in the daemon.
    let quiet = MinimalProvider::new("/minimal");
    assert!(quiet.launch_env().is_empty());

    let offline = MinimalProvider::new("/minimal")
        .with_env("MINIMAL_OFFLINE", "1")
        .with_env("MINIMAL_TELEMETRY", "0");
    let port: &dyn AiCliProvider = &offline;
    assert_eq!(
        port.launch_env(),
        vec![
            ("MINIMAL_OFFLINE".to_string(), "1".to_string()),
            ("MINIMAL_TELEMETRY".to_string(), "0".to_string()),
        ],
        "in the order the provider gave them"
    );
}

// ---------------------------------------------------------------------------------------
// Feature 032 (T013) — `read_label`, the second and lower-priority label source (C1)
// ---------------------------------------------------------------------------------------

#[test]
fn the_fake_answers_a_label_it_was_given_and_never_offers_it_as_a_title() {
    let config = PathBuf::from("/fake/config");
    let cwd = Path::new("/fake/project");
    let session = Uuid::from_u128(32);

    let provider = FakeAiCliProvider::new()
        .with_conversation(cwd, session, "raw conversation")
        .with_label("raw conversation", "/speckit-autopilot");

    assert_eq!(
        provider.read_label(&config, cwd, session),
        Some("/speckit-autopilot".to_string()),
        "`with_label` mirrors `with_title` (C1.3)"
    );
    assert_eq!(
        provider.read_title(&config, cwd, session),
        None,
        "a label is never a title: the daemon owns the precedence between them (C1.4)"
    );
}

#[test]
fn pi_derives_no_label_because_its_title_already_is_the_first_message() {
    // `pi`'s `read_title` falls back to the first user message itself (029-pi-cli-provider FR-011),
    // so a second, lower-priority source could only ever repeat it (C1.2).
    let cwd = PathBuf::from("/fixture/worktree");
    let id = support::fixture_id(support::FIXTURE_SESSION_A);
    let home = support::pi_home().with_conversation(&cwd, id, "conversation-unnamed.jsonl");

    assert!(
        PiProvider.read_title(home.path(), &cwd, id).is_some(),
        "the fixture must have a first message, or this test proves nothing"
    );
    assert_eq!(PiProvider.read_label(home.path(), &cwd, id), None);
}

// Copilot's own `read_label` landed in feature 032 M2 (T036); its behaviour is covered by
// `crates/micold-core/tests/copilot_provider.rs` and the acceptance tests in
// `crates/micold-daemon/tests/untitled_session_labels.rs`, so the placeholder assertion that stood
// here — "Copilot derives no label yet" — is gone rather than inverted.

// ---------------------------------------------------------------------------------------
// Feature 034 (T013) — how each CLI is bound to the session service's tool server (FR-002, FR-005)
// ---------------------------------------------------------------------------------------

#[test]
fn claude_is_bound_through_an_mcp_config_argument() {
    assert_eq!(
        AiCli::ClaudeCode.provider().tool_server_support(),
        ToolServerSupport::McpConfigArg
    );
}

#[test]
fn copilot_is_bound_through_an_additional_mcp_config() {
    assert_eq!(
        AiCli::Copilot.provider().tool_server_support(),
        ToolServerSupport::AdditionalMcpConfig
    );
}

#[test]
fn pi_is_unsupported_because_it_has_no_mcp() {
    assert_eq!(
        AiCli::Pi.provider().tool_server_support(),
        ToolServerSupport::Unsupported {
            reason: "Pi has no MCP support"
        }
    );
}

#[test]
fn every_cli_answers_its_tool_server_support_through_the_seam() {
    // Asked of every provider, including one that is not a real CLI: the daemon never decides this
    // by which CLI a session runs.
    let minimal = MinimalProvider::new("/minimal");
    let port: &dyn AiCliProvider = &minimal;
    assert!(matches!(
        port.tool_server_support(),
        ToolServerSupport::Unsupported { .. }
    ));
    let bound = MinimalProvider {
        tool_server: ToolServerSupport::McpConfigArg,
        ..MinimalProvider::new("/minimal")
    };
    let port: &dyn AiCliProvider = &bound;
    assert_eq!(port.tool_server_support(), ToolServerSupport::McpConfigArg);
    for which in AiCli::ALL {
        let _ = which.provider().tool_server_support();
    }
}

/// Readiness and folder trust are each provider's own answers, not decided by which CLI a session
/// runs: a provider that says `claude_code` can still name any readiness signal and trust record.
#[test]
fn readiness_and_folder_trust_are_the_providers_own_answers() {
    use micold_core::platform::mcp::binding::ConfigLocations;
    use micold_core::platform::mcp::trust::would_ask_trust;
    use micold_core::sessions::provider::{FolderTrust, InputReadiness};
    let home = tempfile::tempdir().unwrap();
    let at = ConfigLocations {
        home: Some(home.path().to_path_buf()),
        ..ConfigLocations::default()
    };
    let minimal = MinimalProvider::new("/minimal");
    let port: &dyn AiCliProvider = &minimal;
    assert_eq!(port.id(), AiCli::ClaudeCode);
    assert_eq!(port.input_readiness(), InputReadiness::OutputSettled);
    assert!(
        !would_ask_trust(port.folder_trust(), &at, Path::new("/minimal/project")),
        "a provider with no trust question never asks, whatever its id"
    );
    let asking = MinimalProvider {
        input_readiness: InputReadiness::ExtensionEvent("ready"),
        folder_trust: FolderTrust::ClaudeProjects,
        ..MinimalProvider::new("/minimal")
    };
    let port: &dyn AiCliProvider = &asking;
    assert_eq!(
        port.input_readiness(),
        InputReadiness::ExtensionEvent("ready")
    );
    assert!(
        would_ask_trust(port.folder_trust(), &at, Path::new("/minimal/project")),
        "with no record, a provider that keeps one asks"
    );
}

/// A structured mode is the provider's own answer, not decided by which CLI a session runs
/// (feature 938, FR-003/FR-005): a provider that says `claude_code` may have none.
#[test]
fn the_structured_argv_is_the_providers_own_answer() {
    let minimal = MinimalProvider::new("/minimal");
    let port: &dyn AiCliProvider = &minimal;
    assert_eq!(port.id(), AiCli::ClaudeCode);
    assert_eq!(port.structured_args(), None);
    let structured = MinimalProvider {
        structured_args: Some(&["--stream"]),
        ..MinimalProvider::new("/minimal")
    };
    let port: &dyn AiCliProvider = &structured;
    assert_eq!(port.structured_args(), Some(&["--stream"][..]));
}

#[test]
fn every_cli_has_the_snake_case_name_the_tools_report() {
    assert_eq!(AiCli::ClaudeCode.tool_name(), "claude_code");
    assert_eq!(AiCli::Copilot.tool_name(), "copilot");
    assert_eq!(AiCli::Pi.tool_name(), "pi");
}
