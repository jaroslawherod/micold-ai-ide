# Research: Default models for coordinators and workers in Settings

Checked against 7017fed7f (#2811 merged) and PR #2990 at 3c2f17c24.

## R1. Where the pair is stored

**Decision**: a table `default_models (tenant_id, role, model)`, one row per role, in the orchestrator's
database.

**Rationale**: the orchestrator has no tenant-wide settings store: `updateSettings` is per daemon and
kept by that daemon. Starts are decided in the orchestrator, for any daemon. One row per role makes two
users' changes of different defaults independent without a read-modify-write.

**Rejected**: *daemon settings*: one copy per machine, and a worker's pod has none yet. *Chart or
environment value*: not changeable at runtime. *Columns on the `implicit` coordinator*: gives that
record a second meaning. *A generic key/value settings table*: no second user of it, and it loses the
typed role.

## R2. Where the default enters the resolution

**Decision**: `SessionPicks::or_model(default)` fills a `Default` model of the coordinator-level picks,
before the existing `WorkerSession::resolve`.

**Rationale**: `resolve` already tells "not named" from an explicit `"default"`, so FR-005 holds without
changing it, and the model alone is touched (FR-006). Everything below (link messages,
`session-picks/1`, stored pod picks, refusals) stays.

**Rejected**: *resolving in the daemon*: a protocol change, and older daemons would miss it. *Writing the
default into each coordinator's record*: it could not follow a later change, and "Default" would be lost.

## R3. When the default is read

**Decision**: at each start, beside the read of the coordinator's record; nothing is cached.

**Rationale**: FR-007 without invalidation. A pod's picks are stored when its start is accepted, so a
waiting start keeps its value. A coordinator's session start resolves in `start_in_area`, where #2811
applies the own choice; a later attempt after a failure is a new start of that session.

**Rejected**: *a cache in `TokenService`*: one more thing to keep right, for two rows. *Storing the pick
on the coordinator's runtime row when its pod is asked for*: then its own choice and its default would be
read at different moments, unlike #2811.

## R4. A failed read

**Decision**: a start logs a warning and goes on as with "Default"; the feed keeps the last pair.

**Rationale**: FR-009. In practice the same database holds the coordinator's record, so a real outage
stops the start before this read.

**Rejected**: *failing the start*: contradicts FR-009.

## R5. The replaced worker session

**Decision**: the replaced session's own picks when it is in the snapshot, also when its model is the
CLI's default. When it is not, the coordinator's worker model, else the Settings default, with the
effort at `Default`.

**Rationale**: FR-005 word for word. `replace` runs in a tick with no record at hand, so the lookup is a
closure on `SessionsEnv`, like its `room`; it is called only in this case.

**Rejected**: *storing each worker's picks on its unit row*: would also recover a model named at the
start, which the spec leaves out.

## R6. How clients learn the pair

**Decision**: an optional field of the snapshot and one new change kind; the write is answered with the
stored pair.

**Rationale**: Settings, the coordinator view and the dialog all need it live (FR-012, FR-013), and all
already read the snapshot. The write notifies the signal that already wakes the feed.

**Rejected**: *a `get_default_models` request*: goes stale in an open page. *Copying the pair onto every
`CoordinatorView`*: an installation without coordinators would have none for Settings, and one change
would resend every row. *A list entity with two rows*: fits `diff.rs` without a new kind, but models a
fixed pair as an open list.

An old browser tab over a new orchestrator does not know the new kind. That is the case for every entity
added so far; the client is deployed with the orchestrator, and a reload cures it.

## R7. The shape of the write

**Decision**: one role per request, with `model` a required string and `"default"` for none.

**Rationale**: a missing or misspelt field is then an error, not a silent reset (FR-003). The MCP tools
name the CLI's default the same way.

**Rejected**: *both values in one request*, like `set_coordinator_choices`: the later of two users would
undo the other's change of the other default. *`null` for none*: an absent field reads the same in serde.

## R8. End-to-end coverage

**Decision**: a Playwright spec on the mock in three engines, a Rust test with a real orchestrator and
daemon over real sockets, and one resolution vector that both the core and the mock are checked against.
With #2990 merged first, also row L26 in Chromium on kind.

**Rationale**: the repository's three-engine suite runs on the mock (`apps/client/playwright.config.ts`).
The constitution counts orchestrator and daemon over real sockets as end to end and wants a cluster only
for faults of Kubernetes, an image or the chart; here there is none. The board already ties its mock to
the orchestrator by a vector. The stand-in CLI hides nothing: what is tested is the argument the daemon
passes, and `--model` itself is #2811's and older ground.

The halves are joined by frame vectors (`default-models-frames.json`) replayed against the real
orchestrator, through `RealOrchestratorApi` and against the mock. No single test covers browser to CLI:
an accepted limit (spec SC-007).

**Rejected**: *a three-engine browser suite on a real stack*: new CI infrastructure for one feature.
*Playwright alone*: proves nothing about the model a session is launched with.

## R9. Where Settings shows it

**Decision**: a section "Coordinators" with one card, after "Projects".

**Rationale**: the pair belongs to no daemon, and the "Daemons" section shows one card per machine. The
index gives each section its own address, so the guide can link `?section=coordinators`.

**Rejected**: *a card in "Daemons"*: reads as a setting of a machine. *In the coordinator dialog*: the
issue asks for Settings.
