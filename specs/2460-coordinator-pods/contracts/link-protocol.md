# Contract: daemon link messages for the state area (core `protocol/messages.rs`, milestone 1)

All three variants and their answers land in **one** edit with one `PROTOCOL_VERSION` bump (the current value + 1;
116 on origin/main `6d4da4ea1`), the `version.rs` comment naming #2453/#2460, and the regenerated `SCHEMA_HASH`. The
daemon announces capability `coordinator-area/1` (`CAP_COORDINATOR_AREA` in `work_order.rs` beside the others); the
orchestrator sends none of these to a daemon that did not announce it.

## Who may send them

Only the orchestrator, on its own conversation over the link. The daemon refuses all three with
`OperationError {kind: Refused}` on any other connection (a local socket, the loopback listener). On the link a
relayed client's conn and the orchestrator's own look alike, so the orchestrator relays none of the three from a
client: it ends that client's conn (`StreamEnded {reason: closed}`) instead (`routing::ORCHESTRATOR_ONLY`).

## `ClientMsg::CoordinatorSessionStart`

`{req, coordinator: String, name: String, provider: AiCli, first_prompt: String, require_existing_area: bool}`

1. `require_existing_area` and no area: `OperationError {kind: NotFound, message: "area_missing"}`; nothing created.
2. No area: create the repository, the layout (data-model.md) and the `state` worktree; register the tagged catalog
   project (`area: Some({coordinator, name})`). A repository whose branch `state` is there but whose worktree is
   lost gets the worktree added again on that branch, history kept (`area_created: false`); what was left at its
   path without a `.git` link is moved aside, not deleted. Only a repository with no `state` branch is removed and
   made again. Creations and removals of areas run one at a time on a daemon.
3. A live session at `Worktree("state")`: `OperationError {kind: Occupied}` naming it (M2).
4. Create one structured session there, role `coordinator`, depth 0, permission mode as the daemon's own creates
   pick it, `first_prompt` as its first prompt.

Answer: `OperationResult::CoordinatorSessionStarted {session: SessionId, area_created: bool}`.

## `ClientMsg::CoordinatorLedgerWrite`

`{req, coordinator: String, content: String}`: replace `ledger.md` in the area and commit it. `NotFound` when the
area is absent. Answer: `OperationResult::Ok`.

## `ClientMsg::CoordinatorAreaRemove`

`{req, coordinator: String}`: kill and delete the sessions at the area, unregister the tagged project, remove the
worktree and the repository directory. Absent area: success (idempotent). Answer: `OperationResult::Ok`.

## Changed in the same bump

The catalog's project entry gains `area: Option<CoordinatorAreaTag {coordinator, name}>` (`#[serde(default)]`), so a
tagged project appears in `CatalogSnapshot` with its tag and the client labels it by the coordinator's name. It is
not in `LinkAnnouncement::project_identities`.

## Unchanged

`SessionCreate`, `ProjectAdd*`, `SessionSummary`.

## Milestone 4: area backup (amendment 2026-12-19, decision D15; split from the restore, D17)

`CoordinatorAreaBundle` lands in one edit with one `PROTOCOL_VERSION` bump (the current value + 1 at implementation
time; 118 on origin/main `26665b315`), the `version.rs` comment naming #2460 M4, and the regenerated `SCHEMA_HASH`. One
new capability, `coordinator-area-backup/1` (`CAP_COORDINATOR_AREA_BACKUP` in `work_order.rs`), is both announced by
the daemon (it sends bundles) and listed in the orchestrator's verdict (`ORCHESTRATOR_CAPABILITIES`: it takes
`CoordinatorAreaBundle`), as `daemon-facts/1` is. Bytes travel base64 in the JSON control frame through the existing
`structured::attachment::picture_bytes` serde helper, not a copy: the optional field uses a new
`picture_bytes::option` submodule beside it in `structured/attachment.rs` (`serialize(&Option<Vec<u8>>)`,
`deserialize -> Option<Vec<u8>>`, calling the existing two functions), on the field as
`#[serde(default, with = "crate::structured::attachment::picture_bytes::option")]`. A 256 KiB part is about 350 KB
encoded, far under the link's `MAX_FRAME_LENGTH` (16 MiB).

### `ClientMsg::CoordinatorAreaBundle` (daemon to orchestrator, control frame)

`{coordinator: String, head: String, size: u64, offset: u64, bundle: Option<Vec<u8>>}`. A bundle goes in parts of at most
256 KiB, back to back and in order, `offset` (default 0) where each part's bytes start and `size` the whole bundle's
length; the daemon's link writer sends a part only when no other frame waits, so no frame holds it past its 9 s
deadline. The orchestrator joins one bundle per link: a part with `offset` 0 starts one, any part out of place, a `size`
over the 4 MiB cap or bytes past `size` drop it, and the bundle is stored once its `size` bytes are in, with that
length as its size. Sent as `DaemonFacts` is: a control frame on
the link, never on a routed conn, and only when the verdict listed `coordinator-area-backup/1`. `head` is the commit of
branch `state`; `size` the bundle's length in bytes; `bundle` the output of `git bundle create --branches`, `None` when
`size` is over the 4 MiB cap (the over-cap notice, one frame, kept only for a `size` over the cap). The orchestrator
answers nothing; a frame from a daemon that did not
announce the capability is ignored, like any other unknown control frame. Who may send it: a daemon, about an area on
it; the orchestrator keeps it only from the daemon of the coordinator's current dedicated instance (FR-023), and for one
coordinator never stores an older frame after a newer one (plan Design 8, *storing*). A daemon that receives it on any
connection answers `OperationError {kind: Refused}`.

## Milestone 5: area restore (amendment 2026-12-19, decisions D15, D17)

`CoordinatorAreaRestore` and its answer land in one edit with a second `PROTOCOL_VERSION` bump (M4's value + 1), the
`version.rs` comment naming #2460 M5, and the regenerated `SCHEMA_HASH`. One new capability,
`coordinator-area-restore/1` (`CAP_COORDINATOR_AREA_RESTORE` in `work_order.rs`), announced by the daemon only (it
takes `CoordinatorAreaRestore`); the orchestrator sends a restore only to a daemon that announced it, so an M4 daemon
is never asked. `bundle` uses the existing `picture_bytes` helper as is (`Vec<u8>`).

### `ClientMsg::CoordinatorAreaRestore` (orchestrator to daemon, on the orchestrator's own conversation)

`{req, coordinator: String, name: String, head: String, bundle: Vec<u8>}`. Orchestrator-only, like the three M1
messages (refused with `OperationError {kind: Refused}` elsewhere; in `routing::ORCHESTRATOR_ONLY`).

1. An area of `coordinator` is there: nothing changes. Answer `CoordinatorAreaRestored {restored: false, head}`,
   `head` the existing area's `state` commit (the orchestrator compares it with the backup's head, FR-024).
2. Else: write `bundle` to a temp file, `git bundle verify`, `git clone` it into the area's repository path, create
   local `main` and `state` from the clone's refs, remove the `origin` remote, add the `state` worktree on the restored
   branch (M1 rule 2's existing-branch path, history kept), write `.git/info/exclude` with `.claude/` as a creation
   does (a clone does not carry it), register the tagged catalog project, start the watcher.
   Answer `CoordinatorAreaRestored {restored: true, head}`, `head` the restored `state` commit.
3. Verify or clone fails: remove what step 2 made; `OperationError {kind: Invalid, message: "bundle_invalid"}`.

Creations, restores and removals of areas run one at a time on a daemon (the M1 `SHAPING` lock in
`state_area.rs`, which `restore()` takes too), so a `CoordinatorSessionStart` sent after a restore
whose answer the orchestrator never got waits until that restore has finished (plan Design 8).

Answer: `OperationResult::CoordinatorAreaRestored {restored: bool, head: String}`.
