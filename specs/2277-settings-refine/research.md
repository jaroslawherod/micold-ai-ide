# Research: Refine Settings

Each decision with the alternatives rejected. D1 and D2 of the spec are the orchestrator's
provisional recommended answers, pending jaro; the plan follows them and R6 and R3 isolate them.

## R1. Registry follows the daemons by write-through plus reconcile

**Decision**: write the registry in `directory.rs` `add`, `add_url` and `forget` after the daemon
accepts, and reconcile a daemon's catalog on connect.

**Why**: write-through gives the 5 s bound while the orchestrator is up (SC-001); reconcile corrects
what happened while it was down or before the fix (FR-004, US1 scenario 5).

**Rejected**: (a) derive Settings' list from the live catalog snapshots only: loses per-project
settings of a project placed nowhere and breaks `relist_placed`, which reads the registry. (b)
reconcile only, no write-through: a change shows up only at the next connect. (c) client merges
registry and sidebar lists: two truths in the UI, and the kind test could not tell the registry was
wrong.

## R2. Reconcile never prunes a stateless daemon that restarted; the registry is its source of truth

**Decision**: the mode is chosen from `restarted` alone. A daemon that restarted (stateless, no
catalog) gets its placements back through `relist_placed`, then an add-only reconcile, in one
spawned task so the two never race (`relist_placed` is spawned async in `link.rs`). A daemon that
did not restart is reconciled in full: placements its catalog does not list are pruned.

**Deviation (recorded)**: for a stateless daemon the registry, not the daemon, owns the project
set, so `relist_placed` resurrects any project that still has a placement. Forget drops the
placement and commits before it acks (data-model.md, *Commit before ack*), so a forgotten project
stays forgotten. A project the user sees but did not forget is never lost. A stale placement (from a
forget that failed to commit, or made while the orchestrator was down) is not placed nowhere and
delete refuses it (`still_placed`); the remedy is to forget the project again, not an automatic prune.

**Why**: #2126 M9 (FR-023) makes the registry the owner of a stateless daemon's projects. Pruning an
empty catalog would delete them all.

**Rejected**: prune always (data loss on every stateless restart); never prune on connect (stale rows
after an offline forget stay forever); choosing the mode from the catalog being empty (races the
async relist). Residual: a stateful daemon whose last project was forgotten locally while the
orchestrator was down and then restarted keeps one stale placement until the user forgets it again; recorded in the quickstart.

## R3. Delete an entry explicitly, never implicitly

**Decision**: new `delete_project` request; refused while the project has a placement; removes the
registry row, token mapping, upstream mappings and, with D1, the credentials mapped to no other
project; the request names those credentials and is refused with the current list when it differs
(race with another editor).

**Why**: FR-003 and the edge case "forgetting keeps stored settings". A project with no placement and
no settings is removed by `drop_placement` itself (nothing to lose).

**Rejected**: delete on forget (loses settings the user may want back); a "hide" flag (a stale row
the user cannot get rid of, SC-002 fails).

## R4. Identity comes from the daemon

**Decision**: the client `Project` row gains `identity`; the orchestrator writes the registry with the
identity the daemon reports in `ProjectSnapshot.identity`, never one it derives.

**Rejected**: derive from the path or URL in the orchestrator: two derivations drift (a
`micold.projectId` override only the daemon sees), which is how one project becomes two entries
(FR-007).

## R5. MCP servers are #2175 upstream credentials mapped to the project

**Decision**: reuse `upstream_credentials` + `project_upstreams`. "Add a server with a token" is
`add_upstream_credential` then `map_project_upstreams` (project's current names plus the new one),
with `remove_upstream_credential` on a failed map. "Pick an existing credential" is only the map.

**Why**: the relay, the header-style auth, the HTTP-only check, the owner-only value file, the audit
by name and the grant hand-over all exist and are tested (#2175 M16). A second store would duplicate
secret handling.

**Consequence**: a name is unique across the orchestrator (`UNIQUE (tenant_id, name)`), not per
project; a clash is shown as "name in use: choose another or pick the existing one" (FR-019 holds,
stricter). Not "env allowlist": that list names environment variables a session may inherit
(`session_env`); an MCP token is never an environment variable, and the leak test reads the session
environment.

**Rejected**: per-project namespaced names (`<project>:<name>`, changes the relay path the agent
sees and the `UpstreamName` charset); a new `project_mcp_servers` table (second secret store);
combined server-side `add_project_mcp_server` request (more API for a two-call sequence the UI can
compensate; revisit if the kind test finds a window).

## R6. D1: credentials deleted with the entry

**Decision**: delete credentials mapped only to the deleted project, after a confirmation that names
them. A credential mapped to another project is kept and only unmapped.

**Rejected**: keep all (orphan secrets on disk that no page shows with a project; the user must find
them on Tokens); delete all mapped (breaks other projects). Pending jaro.

## R7. D2: project prompt replaces the daemon default

**Decision**: `prefill` renders the project's prompt when set (non-empty), else the daemon's.
Same `PromptTemplate::parse` and `render_text`; plus a length bound (`MAX_PROJECT_PROMPT_CHARS`,
8000, new in core; the daemon-wide prompt has none and is left alone).

**Rejected**: append (two templates, double placeholder checks, unclear order); per-user prompt (out
of scope). Pending jaro.

## R8. Layout: one page of cards, a sticky index, no `AppShell`

**Decision**: Settings is a route outside `AppShell`: a top bar with back control and title, a
`SectionIndex` (sticky left rail from 600 px, a chip row under the bar below it, always reachable),
and a scrolling column of `SettingsCard`s (Paper `Card`, `mode="outlined"`, region role). `?section=`
keeps working and scrolls to the card. Per-project groups are nested `SettingsCard`s with
`collapsible`.

**Why**: answers "see where sections start and end" with a visible border, no new dependency, and
reuses the theme tokens, so contrast follows the theme (FR-011).

**Rejected**: keep the existing tab-per-section layout and only restyle (the long column inside a
section stays); a new UI library (spec Assumptions); `position: sticky` via a native-only library
(the client is web, sticky is CSS and is tested in all three engines).

## R9. Refresh by refetch, not a new push

**Decision**: the client refetches the registry on mount, when the snapshot's project set changes,
and every 5 s while mounted; a failed refetch keeps the last list and shows the failure with retry.

**Rejected**: a new registry change feed on the websocket (more protocol for a cheap list); a
long-poll. The 5 s poll is the spec's own bound (FR-005).

## R10. Dependencies

No new crate or package. `react-native-paper` ^5.15.5 supplies `Card`; the implementer confirms the
`Card` `mode` and `accessibilityRole` props on that version. Latest-version check is required, and
recorded here, only if a task turns out to add one.
