# Test list: 3247 (milestone 1, core)

Tests in `crates/micold-core/tests/coordination_settings.rs`.

| Behaviour | Trace |
|---|---|
| The value and source for every combination of present and absent levels (approval, auto-fix) | FR-002, FR-019, SC-001 |
| Auto-fix off is a coordinator value, on is the installation default | FR-004, FR-019 |
| Stored rows: an unreadable approval is required, anything else unreadable is absent | FR-015 |
| A setting without a coordinator level cannot be named | FR-001 |
| A source is `{ level, id?, name? }` | FR-019 |
| Approval per task from coordinator, registered project, installation; coordinators independent | FR-002, FR-015, SC-008 |
| Preview of a coordinator, selection or project change: projects, tasks, no-checks-green, confirmation | FR-012, FR-014 |
| The new requests parse; another choice is answered with the choices | FR-005, FR-001 |
| Setter is a write, preview is owner only | FR-006, FR-011 |
| Refusals and rows on the wire | FR-005, FR-014, FR-019, FR-020 |
