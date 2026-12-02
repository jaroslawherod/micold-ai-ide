# Data model: Add a project by GitHub URL

- **RepoIdentity** (`micold_core::github_url`): `{owner, repo}`, lower-cased, no `.git`; `Display`
  `owner/repo`; `clone_url()` `https://github.com/owner/repo.git`. Built only by `parse_github_url`.
- **CloneState** (`CloneStateWire`, serde tag `state`): `cloning{repo}` | `failed{repo, reason}`. Ready is the
  absence of state, so an invalid pair cannot be built. One type: `repo` rides inside each variant.
- **CloneReason**: `not_found_or_no_access` | `unreachable` | `disk_full` |
  `interrupted` | `other`. No free text.
- **Clone ledger** (`clones.json`, daemon-owned, atomic write like `projects.json`):
  `{ "version": 1, "entries": { "owner/repo": { "dest": "/abs/path", "state": CloneState } } }`.
  Transitions: add -> `cloning`; success -> entry removed (project ready); failure -> `failed`;
  startup `cloning` -> `failed(interrupted)`; retry `failed` -> `cloning`; remove -> entry removed.
- **RepoIdentity::from_project_identity(&ProjectIdentity) -> Option<RepoIdentity>**: `Some` only for a
  `remote:github.com/<owner>/<repo>` identity, via `parse_github_url` on the rebuilt `https://` form;
  `override:`, `local:` and other hosts give `None` (never match, FR-009).
- `repo` (`owner/repo`) rides beside the state on the row (inside each `CloneStateWire` variant; no separate `CloneInfo` type), so the client can Retry by re-adding `https://github.com/<repo>`.
- **ProjectSnapshot.clone** / client API **Project.clone**: `Option<CloneState>`, omitted when ready.
