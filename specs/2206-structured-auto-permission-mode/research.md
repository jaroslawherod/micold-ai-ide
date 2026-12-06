# Research: Structured Auto permission mode (#2206)

Each decision: choice, why, rejected alternatives.

## R1. Where `Auto` sits in the enum

**Decision**: declare `Auto` **last** (after `Bypass`) in `PermissionMode`, but list it **first after
Default** in `ALL` (order of the mode control: Auto, Default, Accept edits, Plan, Bypass; the spec's
dialog pre-selects Auto and lists it first).
**Why**: the daemon wire (client to daemon, and daemon to orchestrator over the orchestrator link) is
postcard on the direct link and JSON on the orchestrator link (`orchestrator_link/dial.rs:405`,
`orchestrator/link.rs:670`). On the JSON link variants go by name and serde defaults an absent field, so
an old daemon fails to decode an unknown `"Auto"` rather than mis-reading it: that is why R2 needs a
capability gate. On the direct link postcard indexes variants by declaration order, so inserting before
`Bypass` would change what `Bypass` means to an older peer (FR-011); there the handshake already requires
the exact version and schema hash (`handshake.rs:117`), so a mismatched peer is refused. The store is JSON
by variant name, so order does not matter there. `ALL` order is presentation only.
**Rejected**: inserting beside `Plan` (shifts `Bypass`'s index); `#[serde(rename)]` or explicit
discriminants (postcard ignores discriminants for derive(Serialize); the order is the contract).

## R2. Keeping an older daemon from decoding `Auto`

**Decision**: bump `PROTOCOL_VERSION` 107 -> 108 (the hash moves because `SessionSummary` gains
`auto_unavailable`; one edit, one bump) and add the daemon capability `permission-auto/1`
(`work_order::CAP_PERMISSION_AUTO`, announced in `orchestrator_link/mod.rs` beside `CAP_MCP_RELAY`).
The orchestrator's `create_session` and `set_permission_mode` refuse an **explicit** `auto` for a daemon
that did not announce it, with a typed refusal `daemon_needs_upgrade`; they never send `Auto` to it. An
**absent** mode (M2 makes Auto the default) resolves to Auto only when the daemon announces the
capability, else to Default: a plain structured create on a daemon between 97 and 107 keeps working, as
today. `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97.
**Why**: the repo's rule (`version.rs:336-344`) is that new frames go only to a peer that announced the
capability, and raising the minimum would cut off every daemon between 97 and 107 from an orchestrator
that otherwise links them (a rolling upgrade of remote daemons would break). On the orchestrator link
(JSON) an old daemon cannot decode `"Auto"`, so the gate is what protects it. `SessionSummary` flows
daemon -> orchestrator; a new daemon sends an extra serde-defaulted field, which a JSON reader of an old
orchestrator ignores or defaults per serde attributes; on the direct client-daemon link the exact version
and hash handshake refuses a mismatch.
**Spec impact**: FR-011, US4 scenario 3 and the edge case on an older daemon said "the protocol version
check refuses". The capability gate plus the unchanged handshake meets their intent (no mis-decode,
nothing created). Those three places are amended in this plan change to "the protocol version check or the
capability gate refuses". No behavior the user sees differs.
**Rejected**: raising `MIN_COMPATIBLE_PROTOCOL_VERSION` to 108 (breaks rolling upgrades, contradicts
the file's "raised only when a wire change breaks the older side" for a change that a capability
isolates); refusing every create to a daemon without the capability (turns every plain structured create
on a 97-107 daemon into `daemon_needs_upgrade`); sending `Auto` as `Default` plus a flag (silent mode loss
for the old daemon, the stall the feature removes); a new frame instead of a variant (duplicates
`SessionCreate`/`SetPermissionMode`).

## R3. Which creators choose Auto (FR-005)

Found by `grep` for `ClientMsg::SessionCreate` and `create_session_in_mode`:
- `orchestrator/directory.rs` (the client API `create_session`, line 1096): **chooses Auto** (from M2) for
  a structured Claude session with no mode, when the daemon announces `permission-auto/1` (R2); the web
  client always sends a mode (M2).
- `server.rs:1584` (the daemon's own handler of `SessionCreate`): **keeps the wire default**; it only
  executes what the frame says.
- `state.rs` `create_session`/`create_session_of_kind` (daemon-internal): `create_session` creates a
  `SessionKind::Terminal` session (state.rs:6153-6166; used by `ops.rs:718` and the MCP `create_session`
  tool in `mcp/tools.rs`), so a non-Default mode is impossible there under `check_mode`; **unchanged**.
  The saved-session terminal-to-structured switch (`state.rs:5557`) is the only daemon-side creator of a
  structured session: it **keeps the stored mode** (Default for a terminal one), because a conversion is
  not a new session the user created; the issue says "Micold starts" for user-created structured sessions.
  The tasks unit verifies by test that a converted session keeps the mode it had.
- Terminal UI: none exists in this workspace (iced retired; `apps/client` is the only client).
**Rejected**: changing `PermissionMode::default()` to Auto (changes every wire absent value and every
stored record without the field: breaks FR-005/FR-006); a daemon-side "new structured session" default
(the daemon cannot tell a user's creation from an old client's frame).

## R4. Client API shape

**Decision**: `CreateSession` gains `permission_mode: Option<ClientPermissionMode>` (absent: Default in M1; from M2 Auto for a
structured Claude create on a daemon announcing `permission-auto/1`, else Default); a new request `SetPermissionMode { daemon, session,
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

**Decision**: the daemon records what it requested. The mode reports are applied off the report thread
(state.rs:8049-8051), so a `default` report written before a Default -> Auto switch's `success` can land
after Auto is kept. Therefore a fallback is detected **only on the `init` report of a launch** (the CLI
falls back at launch: spec edge case), and only while no mode switch is in flight for the session. Rule:
- `init` reports `default` while the stored mode is `Auto` and no switch is in flight: store Default, set
  `Session.auto_unavailable = true`, log once per session, broadcast.
- any report of `auto` **clears** `auto_unavailable` and stores Auto (a switch back to Auto that the CLI
  accepts removes the notice even if an earlier stale `default` set it).
- a `status` report of `default` while the stored mode is Auto is followed as today (stored Default) and
  sets no flag. FR-009 is narrowed to launch and restart for this reason: after a switch the CLI's own
  answer (the `success`, or the refusal reason of FR-003) and the shown mode are the feedback, so no
  notice follows a switch; the CLI's next `auto` report puts it back (the existing 942 behavior, state.rs:8049).
- a report of any other mode leaves the flag alone.
Any user-chosen mode change (`set_permission_mode`, `create`) clears the flag. The flag is persisted
(additive field) so the notice survives a daemon restart until the user acts. A refused switch to Auto
(FR-003) sets nothing: mode and flag stay. "Switch in flight" is the interval between the daemon sending
`set_permission_mode` and the CLI's `success`/error for it; the daemon already tracks the pending control
request for that answer.
**Notice placement**: a one-line inline banner directly above the composer in the session view (same
row family as the effort chip's failure text), text "Auto mode is not available for this session; it
asks before using tools, as in Default.", shown while `auto_unavailable` is true, **not separately
dismissible**: it goes when the user picks a mode (Auto again or another), because that is the action
the notice is about and a dismiss button would add state that can diverge between clients. This answers
clarify's open question.
**Why a flag, not inference**: a session the user set to Default looks identical to a fell-back one;
only the daemon saw the request.
**Rejected**: showing the notice from "Default and was Auto earlier" in the client (the client cannot
know); a transient toast (lost to a client that attaches later, violating "every client sees it");
detecting fallback on any `default` report (a stale report during a switch sticks the notice).

## R6. The report mapping and old research

`from_cli` finds `auto` through `ALL`, so FR-008 needs no new branch; `dontAsk`, `manual`, unknown stay
`None`. The test fixture `mode-change.json` gets an `auto` request/response (recorded shape; the CLI
2.1.337 accepts `set_permission_mode` with `auto` per the issue's note); the plan's verification is a
unit test over the fixture, because the recording script `scripts/capture-permission-prompt.sh` needs
an account. This replaces the statement in feature 942 research R6 that `auto` is never set by the app;
the tasks unit edits that line to point here.

## R7. Stand-in CLI tests (FR-015)

The daemon tests already launch a stand-in that records argv (`structured_permission_mode.rs`: the
test's argv recorder and `launched_mode` at line 92). Added cases: Auto launches `--permission-mode auto`
(fresh, resume, restart, daemon restart from a stored Auto); Default adds no flag; a stored Default is
not rewritten; a stand-in whose `init` reports `default` after an Auto launch yields stored Default,
`auto_unavailable` and one log; **stale-report order**: a `default` `status` report landing after a
Default -> Auto switch's `success` stores Default without the flag, and the CLI's following `auto` report
restores Auto with the flag clear; an `auto` report clears a set flag; `set_permission_mode auto` refused
leaves Default with the reason; a terminal create in Auto is refused with no record; `dontAsk` report
leaves the mode; a `default` `status` report after a **completed switch** to Auto sets no flag and
shows no notice (FR-009 narrowed); a restart or daemon restart into stored Auto whose `init` reports
`default` sets the flag.

## R8. Milestones

Two (plan *Structure Decision*): the Rust wire/launch change, API, probe and the **flip of the create
default** are not in one piece. M1 carries everything that is invisible until used: the enum, wire bump,
capability, launch, fallback flag, `set_permission_mode`, client-API fields and explicit
`permission_mode` on create, with the default of an absent mode still Default, the probe asserting explicit
modes. M2 carries the web control, the mode chip, the notice, **and the flip of the absent-mode default to
Auto** (with its probe assertion), so the default never changes before the notice and the mode display
exist (FR-001, FR-009). FR-018 text for the default is in M2; M1's guide text documents only explicit Auto.
Rejected: one milestone (Rust bump + generated types + TS UI + two languages + e2e in one diff exceeds
what a single review checks well); flipping the default in M1 (silent fallback between milestones); three
(a separate e2e milestone would merge an untested behavior).

## R9. Dependencies

None added. `schemars`, `json-schema-to-typescript`, `react-native-paper` are already pinned by their
lockfiles; no latest-version check is owed because nothing new is adopted.

## R10. E2E on the real daemon image (FR-016, SC-006)

**Decision**: extend `scripts/local-stack-session-probe.sh` (runs in the `local-stack-kind` CI job on a
kind cluster with the real daemon image and `MICOLD_LOCAL_FAKES=1`), the pattern of #2115, #2190 and
#2191. The probe already runs the real binary via the image's own PATH (the `claude --version` check). For
a **structured** launch (argv contains `--output-format stream-json`) the stand-in at `/tmp/fake-bin/claude`
appends its arguments (one per line) to `/tmp/fake-claude-argv.<pid>` and then `exec /usr/local/bin/claude
"$@"`, so the **real Claude Code 2.1.337 parses the real argv** (the #2190 class of failure: a flag the
image's CLI rejects). A terminal create keeps the sleeping fake (`exec sleep 3600`). The probe creates a
structured Claude session through `/api/ws` `create_session` with `auto`, with `default`, with `plan`
(from M2 also with no mode), reads the argv files from the daemon container, and asserts: the flag; the
real CLI does not die at argument parsing (the session is not reported exited with the CLI's `error:
option ... argument ... is invalid`); the session's mode after the CLI's `system/init` (`permissionMode`
`auto`, or `default` as a real fallback, which exercises FR-009 and then asserts `auto_unavailable`); and
`set_permission_mode` to `default` through the API reflected in the row. SC-006 is checked once by
reverting the behavior in a throwaway run, recorded in the PR.
**Offline check (this container, Claude Code 2.1.337, empty HOME, no credentials)**: `claude -p
--output-format stream-json --input-format stream-json --verbose --permission-mode auto` with one user
message reaches `system/init` with `"permissionMode":"auto"` **before** failing (no login: it ends with a
synthetic assistant message and a `result`, exit 1); `--permission-mode bogus` exits at parsing with
"Allowed choices are acceptEdits, auto, bypassPermissions, manual, dontAsk, plan". So both assertions
(parse accepted, init mode `auto`) work offline in the image without an account. If the image's CLI
differs in CI, the parse-exit assertion alone stays mandatory.
**Why**: it is the existing real-image path on kind; a new suite under `crates/micold-e2e` would need its
own chart values, image build and harness entry for the same cluster. The `tokens` suite's `/proc`
argv scan shows the method but runs a different release.
**Rejected**: a sleeping stand-in for structured launches (never parses the flag, the #2190 class);
`crates/micold-e2e` suite (duplicates cluster setup); a unit test only (would not have caught the missing
CLI in the image, the point of #2190).
**Limit**: without an account the real CLI fails after `init`, so the session ends; the assertions read the
argv, the exit-at-parse check and the mode at `init` before that, and do not wait for the session to stay
up. If the daemon resets the mode when a launch fails, the probe reads the row between `init` and the
failure or the daemon's log line for the reported mode.
