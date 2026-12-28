# Data model: Web client usability improvements (2174)

## Wire additions (M2)

### `WorktreeSnapshot.parent_dir` (daemon → orchestrator; `crates/micold-core/src/protocol/messages.rs`)

| Field | Type | Rule |
|---|---|---|
| `parent_dir` | `Option<String>`, `#[serde(default, skip_serializing_if = "Option::is_none")]` | Directory name of the live parent worktree in the same project. `None` when the parent is the project root (`default`), was removed, or no link is recorded. |

Source: `ParentView::live_dir()` (new, `crates/micold-core/src/worktree_parent.rs`) over
`catalog.worktree_parent_views(project)`, through `ParentView::wire()` at both snapshot builders
(`state.rs` discovery overlay and `catalog.rs` catalog-only snapshot). Existing `parent: Option<ParentLabel>` is unchanged.

### `Location.parent_id` (orchestrator → client; `crates/micold-core/src/client_api/messages.rs`)

| Field | Type | Rule |
|---|---|---|
| `parent_id` | `Option<String>`, same serde attributes | `location_id(project_id, Some(parent_dir))` when `parent_dir` names a worktree listed in the same project snapshot; else absent. Never set on the `is_default` location. |

TypeScript: generated `parent_id?: string | null` in `packages/protocol/src/generated/client-api.ts`;
mapped in `packages/protocol/src/wire.ts` to `Location.parentId?: LocationId`
(`packages/protocol/src/types.ts`). The mock fixture (`packages/protocol/src/mock/fixture.ts`) gives
some worktrees a parent, one a parent id that is not listed, and one none.

## Client models (no persistence unless noted)

### Needs-you set (`features/attention/attention.ts`)

- ~~`needsYou(s, open) = (s.state === "waiting" || s.attention === true) && s.id !== open`~~ (BUG-3075).
  `needsYou(s, open, workers) = s.id !== open && asks(s, worker, s.state === "waiting" || s.attention === true)`
  (FR-002, A1), where `workers` maps `ChildRow.session` to its row from `snapshot.children` and
  `asks(s, worker, mark)` is: for a worker,
  `worker.pod?.state !== "unreachable" && (worker.pod?.state === "kept" ||
  (worker.state === "waiting_on_user" && s.state !== "stopped"))`; otherwise `s.state !== "stopped" && mark`.
  An unreachable pod's worker is left to the offline note and the coordinator desk.
- `shownState(s, worker)`: `"idle"` for a worker whose state is `waiting` and for which
  `asks(s, worker, true)` is false, except one whose state is `waiting_on_user`; else `s.state`. It is what the sidebar, Overview and run rows show;
  the wire state and the grouping of runs stay.
- Derived per snapshot; consumers: status bar count, Overview needs-you group, "Need you" jump,
  `AttentionList`, the All sessions badge, and the sidebar row's and run row's marks
  (`asks(s, worker, s.attention === true)`).
- Notifications (`toNotify`): one for each session for which `asks(s, worker, s.attention === true)` became
  true, not in view or with the page hidden, except a worker whose pending `question` is one of
  `needsYouQuestions` (`useQuestionNotifications` announces that one). A worker whose pod is unreachable
  keeps the ids it had, so its return raises nothing again.

**Bugfix**: 2026-12-27 — [BUG-3075] Updated from bugfix patch.

### Triage group (`features/overview/triage.ts`)

`type TriageGroup = "needs-you" | "errors" | "working" | "idle"`; order fixed as written.

| Session | Group |
|---|---|
| `needsYou(s, open, workers)` | needs-you |
| state `error` | errors |
| state `working` | working |
| anything else: state `idle` or `stopped`, or `waiting` without needing the user | idle (A6) |

The open session in view, when `waiting`, is not needs-you (FR-002) and is grouped as idle; so is a
waiting worker that does not wait for the user (BUG-3075). `triageGroup` takes the same `workers` map,
also where run rows are ordered by it (`features/coordination/runs/runs.ts`).
A card (worktree) sits in the group of its most urgent session; a worktree with no session is
listed only in the empty-state path. Groups with no card are omitted; counts are per session.
Offline daemons' sessions are left out of the counts with an offline note (Edge Cases).

### Browser preferences (`platform/preferences.ts`; persisted in `localStorage`)

| Key | Value | Default | Validation |
|---|---|---|---|
| `micold.locale` (existing) | locale code | browser language if in catalog, else `en` (A3) | must be in `available` |
| `micold.theme` | `system` \| `light` \| `dark` | `system` | unknown → default |
| `micold.drawer.width` | integer px | 300 | clamp 240–480; non-number → default |
| `micold.drawer.collapsed` | `true` \| `false` | `false` | anything else → default |

Reads and writes are guarded (`platform/storage.ts`); a throwing storage leaves values in memory for
the page's life. Per browser, never sent anywhere (A4, Principle IV).

### Sidebar tree row (`features/sidebar/tree.ts`)

```ts
type TreeRow =
  | { kind: "daemon"; key: RowKey; daemon: Daemon; children: TreeRow[] }
  | { kind: "project"; key: RowKey; project: Project; children: TreeRow[] }
  | { kind: "worktree"; key: RowKey; location: Location; project: Project; children: TreeRow[] } // sessions, then child worktrees
  | { kind: "session"; key: RowKey; session: Session };
```

- Keys reuse `store.ts`'s `RowKey` scheme, so selection and focus survive re-parenting.
- A project's only top-level child is its `default` worktree row; every other worktree is a
  descendant of it (FR-022).
- Expandable: daemon, project, worktree. `expanded: Set<RowKey>` lives in component state (not
  persisted). Default: daemons, projects and `default` rows expanded.
- Filter: case-insensitive substring on the row's name (project, worktree display name or branch,
  session label); match set + ancestors visible and forced expanded; empty match → "No matches".
- Disabled/greyed: rows under an offline daemon (`isStale`), still focusable.

### Layout state (`features/shell/`)

| State | Where | Notes |
|---|---|---|
| open session | URL `?session=` (existing) | |
| Changes of a location | URL `?changes=<locationId>` (new) | replaces `changesOf` component state |
| Changes file (phone) | URL `&file=<path>` (new) | below 600 px only |
| modal drawer open | shell state + one history entry | Back closes it |
| list scroll offset | ref per level | restored on return to the list |
| Settings section | URL `/settings?section=` | default `account` |

### Shortcut (`features/navigation/shortcuts.ts`)

`{ id, label: MessageId, keys: { mac: string; other: string }, match?(e: KeyboardEvent): boolean,
scope: "global" | "composer" }`; global ones are skipped when the target is a text field or a dialog
is open. Entries: quick switcher (Ctrl/Cmd+K), next/previous session (Alt+Down/Up), new session
(Alt+N / Option+N), shortcut sheet (`?`), send (Enter, display only), new line (Alt/Option+Enter, Shift+Enter, display only), close dialog (Escape,
display only).
