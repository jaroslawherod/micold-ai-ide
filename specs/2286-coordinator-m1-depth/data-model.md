# Data model: depth limit and roles (M1)

## Depth (`micold_core::depth::Depth`, `u8` newtype)

- 0 for `default`; a worktree's is fixed at creation (FR-002, FR-003). Changes only on an adoption the user confirms (spec 1857 FR-018, BUG-2600).
- Derived when not stored: see [plan.md](plan.md) D1.

## MaxDepth (`micold_core::depth::MaxDepth`, `u8` newtype)

| Field / item | Value |
|---|---|
| range | 1 to 4 (`HARD_MAX = 4`); no other value is constructible |
| `Default` | 3 |
| constructor | `TryFrom<i64>`; error names `session.max_depth` and "1 to 4" |
| source | `[session] max_depth` in `daemon.toml`, live, validated by V20 |

## Role (`micold_core::depth::Role`)

`Bot | Lead | Worker`, serialised `bot | lead | worker`. `Role::of(depth, max)`: 0 → Bot;
`depth >= max` → Worker; else Lead. Not stored.

## DepthRefusal (`micold_core::depth::DepthRefusal`)

| Field | Meaning |
|---|---|
| `attempted: Depth` | depth the new worktree would get, or the depth of the worktree a session was asked in |
| `max: MaxDepth` | the maximum in force |
| `target` | `NewWorktree(Option<String>)` or `Session(String)`: drives the message form |

Maps to `OpError { category: DepthLimit, message }` in the daemon.

## Placement (`micold_core::worktree_parent::Placement`)

| Field | Meaning |
|---|---|
| `parent: ParentChoice` | `Default` or `Worktree(dir)` (existing type) |
| `depth: Depth` | the admitted depth of the new worktree |

Private fields; built only by `worktree_parent::place`, which applies the limit. Taken by
`record_worktree_parent` and `StartDefinition.parent`.

## ParentLink (existing, `micold_core::worktree::ParentLink`) — one field added

| Field | Type | Rule |
|---|---|---|
| `parent`, `removed`, `last_name` | unchanged | spec 1857 |
| `depth` | `Option<u8>`, `#[serde(default, skip_serializing_if = "Option::is_none")]` | the child's depth; set by `record`, backfilled by `reconcile`; changed afterwards only by an adoption the user confirms (spec 1857 FR-018, BUG-2600) |

## ParentView (existing, `micold_core::worktree_parent::ParentView`) — one field added

`parent_depth: u8`: 0 for the root, the live parent's depth, `depth − 1` of the stored child depth
for a removed parent (1 when nothing is stored).

## State transitions

- Create (MCP, admitted): link written with `depth = parent depth + 1`.
- Create (app dialog / unparented): no link; depth 1.
- Parent renamed or removed: link's `removed`/`last_name` change as before; `depth` unchanged.
- Adoption *(BUG-2600, spec 1857 FR-018)*: the adopted worktree gets a link with `depth = parent depth
  + 1`; each live worktree below it moves by as much. Refused when any would pass `max_depth`. A create
  in flight is recorded one below where its parent is by then.
- Upgrade: first `reconcile` fills `depth` on links lacking it.
- `max_depth` lowered: nothing stored changes; roles and refusals read the new maximum.
