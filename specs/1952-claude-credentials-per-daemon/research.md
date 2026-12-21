# Research: Claude credentials per daemon

Verified 2026-12-08 against Claude Code's provider docs (code.claude.com/docs/en/amazon-bedrock,
google-vertex-ai, microsoft-foundry).

## D1. Provider selection and credential variables

| Provider | Select | Credential | Form of credential |
|---|---|---|---|
| Bedrock | `CLAUDE_CODE_USE_BEDROCK=1` | `AWS_SHARED_CREDENTIALS_FILE=<path>` | path (AWS SDK reads the file) |
| Vertex | `CLAUDE_CODE_USE_VERTEX=1` | `GOOGLE_APPLICATION_CREDENTIALS=<path>` | path (service-account JSON or ADC config) |
| Foundry | `CLAUDE_CODE_USE_FOUNDRY=1` | `ANTHROPIC_FOUNDRY_API_KEY=<key>` | content: no path variable exists |

Non-secret settings stay in `[[ai.cli]] env`: `AWS_REGION`, `AWS_PROFILE`; `CLOUD_ML_REGION`,
`ANTHROPIC_VERTEX_PROJECT_ID`; `ANTHROPIC_FOUNDRY_RESOURCE`. Docs list them per provider.

Correction to the spec's clarified assumption: "the daemon never reads the file" holds for Bedrock
and Vertex only. Foundry's API key can only be passed as a value, so the daemon reads the file at
session start and puts the content in the Claude process environment, as it already does for
Codex's `OPENAI_API_KEY` (`api_key_env_variable`). FR-003 still holds: the content is not stored,
logged or relayed. The existing Claude design keeps key content out of the environment
(`state.rs` `with_configured_env`, SC-008: `ps`/`/proc`); that is accepted for Foundry because the
variable is the only way in, and `token_file` already puts `CLAUDE_CODE_OAUTH_TOKEN` in the
Claude process environment the same way. The environment is set on the Claude process only.

Rejected: `AWS_BEARER_TOKEN_BEDROCK` (value only, no gain over the shared-credentials file);
`apiKeyHelper` for Foundry (it feeds the Anthropic API key path, not the Foundry variable);
Foundry bearer token (`ANTHROPIC_FOUNDRY_AUTH_TOKEN`) and Entra ID, Bedrock bearer token (`AWS_BEARER_TOKEN_BEDROCK`) and env-exported access keys: not file routes; out of the issue.

## D2. Where the daemon adds the variables

`with_configured_env` in `crates/micold-daemon/src/state.rs` already builds the Claude launch
overlay. Add the provider variables there, after the entry's `env`, so only that launch gets them
(FR-002). A pure `provider_env(provider, path) -> Vec<(name, value)>` in `ai_cli.rs` holds the
table; Foundry's value is supplied by the caller after reading the file. Rejected: a global env
var on the daemon (every process would see it); a placed `settings.json` `env` block (writes the
secret path into a file in the config dir, and Foundry's value would sit on disk).

## D3. Config shape

`provider = "bedrock" | "vertex" | "foundry"` and `provider_file` on the `claude_code` entry only
(other CLIs refused, as V7 does). `provider_file` is a `SecretPath` (existing redaction). Both keys
required together. Mutually exclusive with `api_key_file`, `sign_in_file`, `token_file`,
`use_machine_sign_in` (FR-004). The selection/credential variables of D1 join the reserved list
so `env` cannot set them (V16). Rejected: three separate keys (`bedrock_file`...): more refusal
rules; a provider table: not matching the entry-per-CLI model.

## D4. State check

Run `claude auth status` with the launch environment of a Claude session (so provider routes see
their variables), timeout 10 s, output captured not logged. Parse only the signed-in flag and the
method; every other field is dropped before the value leaves the parser (FR-006). Anything
unparseable, a non-zero exit with no clear signed-out signal, a timeout or a missing binary is
`unknown` with a fixed reason string (`not installed`, `timed out`, `unrecognised output`).
Single-flight: one in-flight future shared by all callers, result cached with its time. Session
starts never await it (FR-005). First task is a probe test with a fake binary in all output shapes;
the real output format is confirmed there and recorded in contracts/claude-state.md. Risk: if
`claude auth status` does not reflect provider routes, the provider route reports method from
configuration and state `unknown` with reason `provider route not verifiable`, never `signed in`.

## D5. Relay and refresh

The daemon refreshes at start, on a session start failure with `authentication_failed`, and on a
`refresh_claude_state` request. The report rides a new `DaemonMsg::ClaudeState { report }` (`protocol/messages.rs`, beside
`DaemonMsg::EnvNotice`), sent on connect and after each check, handled in `orchestrator/list.rs`
and kept per daemon for `DaemonDetail.claude_state`. The refresh action is a client operation the
orchestrator forwards to the daemon as a new `ClientMsg::ClaudeStateRefresh`, beside
`ClientMsg::EnvNoticeAck`. (`status_relay.rs` is the Claude Code status-line relay: unrelated.)
The report goes in `DaemonDetail.claude_state` (optional, so an older daemon shows
`unknown`/absent, never `signed in`). The client treats a report older than 5 minutes as stale:
shows its check time and a refresh button (FR-011). Rejected: polling by the client (load,
and FR-005 single-flight already bounds it); a second endpoint outside `DaemonDetail` (two sources
of one fact).

## D6. Docs link on the sign-in notice

`transcript.signInNeeded` (en, pl) gains a link to the docs anchor `#claude-code-routes` of the
daemon configuration guide; the client holds the URL as one constant used by both the notice and
the settings row.

## D7. Docs and terms

New section in `daemon-configuration.md`: provider keys, per-provider example, secret-file rule,
Kubernetes Secret mount, the quoted terms (Consumer Terms, Commercial Terms, Usage Policy, Claude
Code legal and compliance page) with source URL and fetch date, and the pointer to Anthropic. The
passages are chosen from the live pages when the docs task runs; the task records the date.
