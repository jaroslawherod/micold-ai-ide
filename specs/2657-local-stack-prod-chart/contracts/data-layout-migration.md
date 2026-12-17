# Contract: the data directory layout and the carry-over (M2)

Spec: FR-006, FR-013, FR-020 to FR-027, US5. Layout and files: [data-model.md](../data-model.md). Decisions: [research R7, R8, R9, R13, R14](../research.md).

## Mapping

| Old (sidecar release) | New (pod topology) | How it moves |
|---|---|---|
| `daemon-<i>/` (`daemon.toml`, `daemon/`, `repos/`, `home/`, `run/`, `seed/`) | `daemon-pvc-<i>/` | `cp -a`, same absolute paths, then the pod's `seed` init rewrites `daemon.toml` |
| `orchestrator/` (data dir of the orchestrator; no `ca/` in a sidecar stack) | `orchestrator-pvc/` | `cp -a` without any `ca/` (the CA is `secrets/ca.*`) |
| `postgres/` + `postgres-password` | CloudNativePG database in `cnpg/` | logical dump from a copy, restore through `psql` |
| none | `secrets/`, `layout`, `migration/` | generated or recorded |

Old paths are never written, renamed or removed by `up`, `down`, the migration or its failure. Only `reset` and `remove-old-layout --yes` remove them.

## Classification (before any change; a pure function of the directory listing)

| Class | Condition | `up` |
|---|---|---|
| `empty` | no entries (a `.probe.*` file ignored) | new layout, no migration |
| `new` | `layout` = `pods-v1`, no old path | normal |
| `old` | no `layout`, and one of `postgres/PG_VERSION`, `postgres-password`, `daemon-<i>/daemon.toml` | migrate |
| `both` | `layout` and an old path | `migration/state` decides: `verified` behaves as `new` (the old paths are kept; late daemons below); an earlier phase resumes |
| `foreign` | anything else non-empty | refuse before any change (exit 1) |

A kept cluster without the data mount for this directory is refused as today. A directory that looks like a stack made before #2071 (no data directory at all) is out of scope.

## Phases (`migration/state`, written atomically after the phase's work and its own check)

Each phase begins by removing only its own partial output, so a rerun repeats it from its start. `MICOLD_LOCAL_MIGRATE_STOP_AFTER=<phase>` exits 75 once that phase is recorded.

| Phase | Work | Check before recording | Old data touched |
|---|---|---|---|
| `preflight` | classify; list `daemon-<i>`; `du` of `postgres/`, `orchestrator/`, `daemon-*/` through a read-only helper mount; `df` of the data directory; image and tool presence | free space at least 1.25 times the sizes of the old paths that will be copied plus 256 MiB, else `migration: not enough free space in <data>: need <n> MiB, have <m> MiB` and what to free (exit 1); every old path readable | no |
| `quiesced` | old cluster running: scale the old `deployment` and `statefulset` to zero and wait until their pods are gone; stopped node: nothing (it is not started); then `kind delete cluster micold-local`; write `old.digest` through read-only mounts | digest written for every old path | workloads stopped only |
| `copied` | for each `i` below `MICOLD_LOCAL_DAEMONS` with an old `daemon-<i>`, `cp -a` into `daemon-pvc-<i>`; `orchestrator/` into `orchestrator-pvc/`; a sentinel `.carrying` marks a partial copy of ours and is the only thing a rerun may clear | the file listing (path, size, mode, uid) and every file's SHA-256 of source and copy equal | no (read-only mounts) |
| `dumped` | copy `postgres/` to `migration/pgdata-copy/`; in one helper container (the pinned `postgres.image`, UID 70, no network, socket only) start Postgres on the copy, `pg_dump --no-owner --no-privileges` the application database to `migration/dump.sql` (0600), run the table digest and `expected.json` queries, stop it; remove the copy | `dump.sql` loads in the same helper into an empty database and the table digests equal | no |
| `restored` | the normal install brings up the cluster, operator, Secrets and the release at `daemons.count=0`; scale the orchestrator to zero; `DROP SCHEMA public CASCADE; CREATE SCHEMA public;` and `psql -v ON_ERROR_STOP=1 --single-transaction` of `dump.sql` in the database pod; table digests of the restored database equal `dumped`'s | digests equal | no |
| `enrolled` | tokens minted bound to every `local-<i>` below the count (carried or new), `helm upgrade` to `daemons.count=N`; wait until every daemon pod is Ready and `daemon_details` lists it online | every carried daemon online | no |
| `verified` | `local-stack-verify.mjs`: the project, session and daemon lists equal `expected.json` (same ids and titles; an ended session keeps its state; a session that was running shows as a session does after a daemon restart: not resumed, startable again); the marker rows (every restored table digest) present; each carried daemon's `home/` sign-in files present in its pod; `old.digest` recomputed through read-only mounts equals the recorded one | all of these | no (digest compared) |

Order within `up`: `preflight`, `quiesced`, `copied`, `dumped` run before the cluster exists (so the interruption tests M6 are cheap); `restored`, `enrolled`, `verified` run inside the normal install. After `verified`, `up` goes on to the summary.

## Failure (FR-026)

Any check that fails: print `local-stack: migration failed at <phase>: <check>: <detail>` and `what to do: <step>` (free space: free `<n>` MiB; unreadable path: fix its permissions or run the previous commit's script;
digest mismatch: nothing was changed in the old directories, rerun, or open an issue with the printed digests), exit 1, record nothing for that phase, never touch an old path. The previous script
(the fixture of M2 in the e2e, the previous commit's script for a developer) starts the old stack on the old data because the old directories are unchanged and the cluster it needs is recreated from them.

## Resume and idempotence (FR-023)

- A rerun starts at the phase after the recorded one. Repeating a recorded phase's check is allowed and changes nothing.
- `verified` is terminal: no later run copies, dumps or restores; state written after it (a new project, a new session) is never overwritten. A second run changes no file of the data directory except what a normal reuse changes (restarts, the one-time link).
- A seeded stop after any phase and a rerun end in the same state as an uninterrupted run (no duplicated or missing row: the restore replaces the schema, it never appends).
- The new stack is not shown (no summary, no link) until `verified`.

## Different daemon counts (FR-024)

- More old directories than `MICOLD_LOCAL_DAEMONS`: the extra `daemon-<i>` is not copied and not touched; the whole database is restored, so its sessions and projects are present and its daemon is listed offline until it comes over; the summary names it. The old database is untouched either way.
- The count is raised after `verified`: `up` carries each newly in-range ordinal that has an old directory (phases `copied` and `enrolled` for that ordinal only, recorded in `migration/carried`), then its verification; the state stays `verified`.
- Fewer old directories than the count: the missing ordinals get empty `daemon-pvc-<i>` and enroll as new daemons; the summary says so.

## Daemon identity (R9)

The carried `daemons`, `projects` and `sessions` rows name `local-<i>`; the pod announces `local-<i>` with a certificate for that id after enrolling with a token bound to it. If the orchestrator refuses a certificate-linked daemon id that
a socket link registered, the migration deletes that one `daemons` row in the new database before `enrolled`, never in the old one; M4 shows which applies.

## Removal (FR-027)

`remove-old-layout --yes` as in [cli.md](cli.md): requires `verified`; compares nothing else; removes `postgres/`, `postgres-password`, `orchestrator/`, `daemon-<i>/` only; the new layout and the running stack are untouched; a second call finds nothing and exits 0.
After it a `both` directory classifies as `new`.
