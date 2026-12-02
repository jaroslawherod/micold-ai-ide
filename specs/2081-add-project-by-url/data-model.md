# Data model: Add a project by GitHub URL

- **RepoIdentity** (`micold_core::github_url`): `{owner, repo}`, lower-cased, no `.git`; `Display`
  `owner/repo`; `clone_url()` `https://github.com/owner/repo.git`. Built only by `parse_github_url`.
- **CloneState** (`CloneStateWire`, serde tag `state`): `cloning` | `failed{reason}`. Ready is the
  absence of state, so an invalid pair cannot be built.
- **CloneReason**: `not_found_or_no_access` | `unreachable` | `disk_full` | `no_clone_root` |
  `interrupted` | `other`. No free text.
- **Clone ledger** (`clones.json`, daemon-owned, atomic write like `projects.json`):
  `{ "version": 1, "entries": { "owner/repo": { "dest": "/abs/path", "state": CloneState } } }`.
  Transitions: add -> `cloning`; success -> entry removed (project ready); failure -> `failed`;
  startup `cloning` -> `failed(interrupted)`; retry `failed` -> `cloning`; remove -> entry removed.
- **ProjectSnapshot.clone** / client API **Project.clone**: `Option<CloneState>`, omitted when ready.
