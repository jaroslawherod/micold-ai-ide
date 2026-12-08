# Data model: project git author (#2261)

No stored entity changes. Existing shapes, for reference:

| Shape | Where | Fields |
|---|---|---|
| `GitIdentity` (wire) | `crates/micold-core/src/project_registry.rs:85` | `name`, `email`; built only by `GitIdentity::new` (trimmed, validated) |
| `RegistryProjectEntry.gitIdentity` | `packages/protocol/src/api.ts:235` | `{ name; email } \| null` |
| `RegistryPatch.gitIdentity` | `packages/protocol/src/api.ts:250` | `{ name; email } \| null \| undefined`: object sets, `null` clears, absent keeps |

New client-only shapes (`apps/client/src/features/settings/gitAuthor.ts`):

```ts
type GitAuthorCheck =
  | { ok: true; author: { name: string; email: string } | null } // null: both empty = clear
  | { ok: false; field: "name" | "email"; message: MessageId };
```

State: per project row, `name` and `email` drafts (strings) and the last `GitAuthorCheck` error. Drafts
are seeded from the stored author and re-seeded when the stored value changes; they are never sent
unless valid.

Transitions: stored `null` -> valid Save -> stored author; stored author -> Save changed -> new author;
stored author -> Clear (or Save both empty) -> `null`; any failure -> stored value and drafts unchanged.
