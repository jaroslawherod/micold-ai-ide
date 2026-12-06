# Research: Structured Auto permission mode (#2206)

Each decision: choice, why, rejected alternatives.

## R1. Where `Auto` sits in the enum

**Decision**: declare `Auto` **last** (after `Bypass`) in `PermissionMode`, but list it **first after
Default** in `ALL` (order of the mode control: Auto, Default, Accept edits, Plan, Bypass; the spec's
dialog pre-selects Auto and lists it first).
**Why**: the daemon wire is postcard, where a variant's index is its declaration order; inserting
before `Bypass` would change what `Bypass` means to an older peer (FR-011). The store is JSON by variant
name, so order does not matter there. `ALL` order is presentation only.
**Rejected**: inserting beside `Plan` (shifts `Bypass`'s index); `#[serde(rename)]` or explicit
discriminants (postcard ignores discriminants for derive(Serialize); the order is the contract).

## R2. Keeping an older daemon from decoding `Auto`

**Decision**: bump `PROTOCOL_VERSION` 107 → 108 (the hash moves because `SessionSummary` gains
`auto_unavailable`; one edit, one bump) and add the daemon capability `permission-auto/1`
(`work_order::CAP_PERMISSION_AUTO`, announced in `orchestrator_link/mod.rs` beside `CAP_MCP_RELAY`).
The orchestrator's `create_session` and `set_permission_mode` refuse `Auto` for a daemon that did not
announce it, with a typed refusal naming that the daemon needs an upgrade; they never send `Auto` to it.
`MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97.
**Why**: the repo's rule (`version.rs`) is that new frames go only to a peer that announced the
capability, and raising the minimum would cut off every daemon between 97 and 107 from an orchestrator
that otherwise links them (a rolling upgrade of remote daemons would break). `SessionSummary` flows
daemon → orchestrator; a new daemon sends an extra serde-defaulted field to an old orchestrator, and
postcard cannot skip trailing fields, so that direction is covered by the existing version/hash
handshake for the direct client↔daemon link (hash mismatch refuses), and by the orchestrator range
for the link (an old orchestrator never links a 108 daemon outside its own range, as for 107 earlier).
**Spec impact**: FR-011 and US4 scenario 3 say "the protocol version check refuses". The capability gate
plus the unchanged hash handshake meets their intent (no mis-decode, nothing created); the tasks unit
adjusts the wording of US4.3 to "the protocol check or the capability gate refuses" in the same commit as
the test. No behavior the user sees differs.
**Rejected**: raising `MIN_COMPATIBLE_PROTOCOL_VERSION` to 108 (breaks rolling upgrades, contradicts
the file's "raised only when a wire change breaks the older side" for a change that a capability
isolates); sending `Auto` as `Default` plus a flag (silent mode loss for the old daemon, the stall the
feature removes); a new frame instead of a variant (duplicates `SessionCreate`/`SetPermissionMode`).

## R3. Which creators choose Auto (FR-005)

Found by `grep` for `ClientMsg::SessionCreate` and `create_session_in_mode`:
- `orchestrator/directory.rs` (the client API `create_session`, line 1096): **chooses Auto** for a
  structured Claude session with no mode; the web client always sends a mode (M2).
- `server.rs:1584` (the daemon's own handler of `SessionCreate`): **keeps the wire default**; it only
  executes what the frame says.
- `state.rs` `create_session`/`create_session_of_kind` (daemon-internal, Default): used by the daemon's
  MCP agent tools (`mcp/tools.rs` `create_session`), sessions from a work order and saved-session
  switches (`state.rs:5557`, terminal to structured). **Listed with a reason, unchanged**: an agent's
  child session or a conversion carries the parent's or the stored mode, not the user's choice; the
  issue says "Micold starts" for user-created structured sessions. The tasks unit verifies by test
  that a converted session keeps the mode it had (Default for a terminal one).
- Terminal UI: none exists in this workspace (iced retired; `apps/client` is the only client).
**Rejected**: changing `PermissionMode::default()` to Auto (changes every wire absent value and every
stored record without the field: breaks FR-005/FR-006); a daemon-side "new structured session" default
(the daemon cannot tell a user's creation from an old client's frame).

## R4. Client API shape

**Decision**: `CreateSession` gains `permission_mode: Option<ClientPermissionMode>` (absent: Auto for a
structured Claude create, Default otherwise); a new request `SetPermissionMode { daemon, session,
mode }` (answered `ok`, or `refused` with the CLI's reason, as `SetEffort`); `Session` row gains
`permission_mode` (always present for a structured session, absent for terminal) and
`auto_unavailable` (omitted when false). `ClientPermissionMode` is a new snake_case enum (`auto`,
`default`, `accept_edits`, `plan`, `bypass`) with `From` conversions to the core enum.
**Why**: `PermissionMode` derives no `JsonSchema` and serializes as `"AcceptEdits"`; the client API's
names are snake_case and generated to TS; giving the core enum a schema or renaming it would touch the
store and wire (FR-011). A separate small enum keeps the generated union closed (Principle V).
**Rejected**: a string field (open set, validation at runtime); `JsonSchema` on `PermissionMode` with
serde renames (changes disk and wire names).

## R5. Fallback detection and the notice (FR-009; plan question left by clarify)

**Decision**: the daemon records what it requested. When a mode report arrives (`init` or `status`) with
`default` and the session's stored mode is `Auto`, it stores Default, sets `Session.auto_unavailable =
true`, logs once per session and broadcasts. Any user-chosen mode change (`set_permission_mode`,
`create`) clears the flag. A report of any other mode leaves the flag alone. The flag is persisted
(additive field) so the notice survives a daemon restart until the user acts. A refused switch to Auto
(FR-003) sets nothing: mode and flag stay.
**Notice placement**: a one-line inline banner directly above the composer in the session view (same
row family as the effort chip's failure text), text "Auto mode is not available for this session; it
asks before using tools, as in Default.", shown while `auto_unavailable` is true, **not separately
dismissible**: it goes when the user picks a mode (Auto again or another), because that is the action
the notice is about and a dismiss button would add state that can diverge between clients. This answers
clarify's open question.
**Why a flag, not inference**: a session the user set to Default looks identical to a fell-back one;
only the daemon saw the request.
**Rejected**: showing the notice from "Default and was Auto earlier" in the client (the client cannot
know); a transient toast (lost to a client that attaches later, violating "every client sees it").

## R6. The report mapping and old research

`from_cli` finds `auto` through `ALL`, so FR-008 needs no new branch; `dontAsk`, `manual`, unknown stay
`None`. The test fixture `mode-change.json` gets an `auto` request/response (recorded shape; the CLI
2.1.337 accepts `set_permission_mode` with `auto` per the issue's note); the plan's verification is a
unit test over the fixture, because the recording script `scripts/capture-permission-prompt.sh` needs
an account. This replaces the statement in feature 942 research R6 that `auto` is never set by the app;
the tasks unit edits that line to point here.

## R7. Stand-in CLI tests (FR-015)

The daemon tests already launch a stand-in that records argv (`structured_permission_mode.rs:95`
`value_of`). Added cases: Auto launches `--permission-mode auto` (fresh, resume, restart, daemon
restart from a stored Auto); Default adds no flag; a stored Default is not rewritten; a stand-in that
reports `default` after an Auto launch yields stored Default, `auto_unavailable` and one log;
`set_permission_mode auto` refused leaves Default with the reason; a terminal create in Auto is
refused with no record; `dontAsk` report leaves the mode.

## R8. Milestones

Two (plan *Structure Decision*): the Rust wire/launch change with the probe, then the web control.
Rejected: one milestone (Rust bump + generated types + TS UI + two languages + e2e in one diff exceeds
what a single review checks well); three (a separate e2e milestone would merge an untested behavior).

## R9. Dependencies

None added. `schemars`, `json-schema-to-typescript`, `react-native-paper` are already pinned by their
lockfiles; no latest-version check is owed because nothing new is adopted.

## R10. E2E on the real daemon image (FR-016, SC-006)

**Decision**: extend `scripts/local-stack-session-probe.sh` (runs in the `local-stack-kind` CI job on a
kind cluster with the real daemon image and `MICOLD_LOCAL_FAKES=1`), the pattern of #2115, #2190 and
#2191. Its stand-in `claude` first appends `"$@"` (one argument per line, NUL-free) to
`/tmp/fake-claude-argv.<pid>`; the real `claude --version` check stays. The probe creates a structured
Claude session through `/api/ws` `create_session` with no mode, with `default`, with `plan`, reads the
argv files from the daemon container, and asserts the flag, the session row's mode, and `set_permission_mode`
to `default` through the API reflected in the row. Removing the behavior fails it (SC-006 is checked once
by reverting `Auto` default in a throwaway run, recorded in the PR).
**Why**: it is the existing real-image path on kind; a new suite under `crates/micold-e2e` would need its
own chart values, image build and harness entry for the same cluster. The `tokens` suite's `/proc`
argv scan shows the method but runs a different release.
**Rejected**: `crates/micold-e2e` suite (duplicates cluster setup); a unit test only (would not have
caught the missing CLI in the image, the point of #2190).
**Limit**: the stand-in does not speak stream-json, so the session shows a launch failure after the argv
is recorded; the assertions read the argv and the row's requested mode before that, and the probe does
not wait for the session to stay up. If the daemon marks a failed launch and resets the mode, the tasks
unit has the stand-in answer one `init` line (`permissionMode` echoing its flag) instead; both are
stand-in-only and never stand in for the assertion (FR-016).
