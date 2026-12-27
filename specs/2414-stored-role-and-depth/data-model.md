# Data model: stored role and depth (M1b)

## Role (`micold_core::depth::Role`)

`Coordinator | Worker`, serialised `coordinator | worker`. Stored, never computed. Replaces `Bot | Lead | Worker` and `Role::of`.

## Standing (`micold_core::depth::Standing`)

| Field | Meaning |
|---|---|
| `role: Role` | fixed at creation |
| `depth: Depth` | fixed at creation (M1a rules). Changes only on an adoption the user confirms (spec 1857 FR-018, BUG-2600). |

Private fields. `Standing::worker(Depth)` is the only constructor this milestone. Serialised as `{"role":..,"depth":..}` where stored on its own.

## ParentLink (`micold_core::worktree::ParentLink`)

Existing fields plus `role: Option<Role>`, `#[serde(default, skip_serializing_if = "Option::is_none")]`. `None` means written before this feature, reported `worker`. `backfill` stores the migration value on a link that lacks one.

## WorktreeStanding (`worktree_roles`, `store.rs`)

`BTreeMap<WorktreeId, Standing>`, one entry for each created worktree that has no `ParentLink`. Defaulted (empty) when absent. Written by `worktree_parent::record` even when the placement is `None` (the app path `ops.rs` `record_worktree_parent(.., None)` calls it); a worktree found only by `reconcile` has no entry and reads the migration default. Dropped by `retire` (which `forget` and `reconcile` call for non-live worktrees).

## Placement (`worktree_parent::Placement`)

Gains `standing: Standing` (the `depth` field is replaced by `standing.depth`). Built only by `place`.

## SessionRecord (`StoredSession`, `Session`)

Gains `role: Option<Role>` and `depth: Option<u8>` (`#[serde(default)]`, skipped when `None`). `Session` holds a `Standing`; load of `None` gives `Standing::worker(depth of location)`, computed by the catalog after load (it holds the parent views; `session_records.rs` does not).

## Lookup for reporting

`standing_of(dir)`: the link's `role` and `depth`, else the `worktree_roles` entry, else (link-less, no entry, or old data) `Standing::worker(derived depth)`.

## Transitions

- create (MCP): `Placement` (worker, depth from `place`), recorded after the depth check passes; refusal records nothing.
- create (app): link-less, `worktree_roles` entry `Standing::worker(Depth(1))`; a session gets `Standing::worker(depth of its location)`.
- rename, parent removal, `reconcile` of live worktrees: keep role and depth.
- max depth change: touches nothing stored.
