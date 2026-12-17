# Contract: the data directory layout and the carry-over (M2)

Spec: FR-006, FR-013, FR-020 to FR-027, US5. Layout and files: [data-model.md](../data-model.md). Decisions: [research R7, R8, R9, R13, R14](../research.md).

## Mapping

| Old (sidecar release) | New (pod topology) | How it moves |
|---|---|---|
| `daemon-<i>/` (`daemon.toml`, `daemon/`, `repos/`, `home/`, `run/`, `seed/`) | `daemon-pvc-<i>/` | `cp -a` in a helper pod, same absolute paths, then the pod's `seed` init rewrites `daemon.toml` |
| `orchestrator/` (data dir of the orchestrator; no `ca/` in a sidecar stack) | `orchestrator-pvc/` | `cp -a` without any `ca/` (the CA is `secrets/ca.*`) |
| `postgres/` + `postgres-password` | CloudNativePG database in `cnpg/` | logical dump from a copy, restored by `psql` as the `app` role |
| none | `secrets/`, `layout`, `migration/` | generated or recorded |

Old paths are never written, renamed or removed by `up`, `down`, the migration or its failure. Only `reset` and `remove-old-layout --yes` remove them.

## Helpers run in the cluster (Constitution IV)

Every step of the migration that reads or writes data (sizes and free space, copies, digests, the temporary Postgres and its dump, the restore, the removal) is a `Job` (`backoffLimit: 0`) in the new kind cluster
`micold-local`: the steps that need no Secret (copies, digests, dump, removal) in the namespace `micold-migrate`; the `restore` Job and the daemon-identity row-delete Job (R9) in the release namespace `micold`, because a pod mounts a Secret only from its own namespace and `<cluster>-app` lives there (no copy of the password into another namespace, none in argv or env). No `$CONTAINER_RT run`, no Postgres outside the cluster; the host side only runs `kubectl`, `kind`, `helm`, `node` and `openssl`, and reads what the layout already lets it read.

- **Image**: the chart's `postgres.image` (`postgres:18.7-alpine3.24`, which carries busybox `cp`, `du`, `df`, `find`, `stat`, `sha256sum`, and `postgres`, `pg_dump`, `psql`); one image for every helper. The script loads it into the node with `kind load docker-image` when the host runtime has it, and otherwise
  the node pulls it; a failed pull is a failed `preflight` check (`migration: cannot get the helper image <name>: <reason>`, exit 1, nothing changed).
- **Mounts** (templates in `scripts/lib/local-stack-migrate-jobs.yaml`, placeholders for names only, never a secret): the data directory as the node sees it (`/var/micold-local`, the `deploy/kind/local.yaml` mount, unchanged) is a `hostPath` volume mounted twice: whole and `readOnly: true` at `/old` (the only way a helper reads an old path), and
  rw only through `subPath` mounts of the new-layout directories it writes (`/new/daemon-pvc-<i>`, `/new/orchestrator-pvc`, `/new/migration`). A write through an old path therefore fails in the kernel, not by care.
- **Users**: copies and digests run as UID 0 (old files have foreign owners and `cp -a` keeps them), with `umask 077` for files they create in `migration/`; the restore and row-delete Jobs run as UID 70 (reading `dump.sql` as its owner, `0600` owned by 70; no root); the temporary Postgres and `pg_dump` run as UID 70 (the old built-in Postgres's owner), listening on a Unix socket only (`listen_addresses=''`).
- **No secret in argv or env**: the restore reads the `app` password from the Secret `<cluster>-app` mounted as a file into a `PGPASSFILE` the helper writes under `/tmp`; the dump needs none (socket, local trust on the copy). The `restore` and row-delete Jobs run in `micold` with the `readOnly` `/old` mount unnecessary: they read only `migration/dump.sql` through a `readOnly` `subPath` mount of `/new/migration`.
- On a failed Job the script prints its pod's logs and `describe` (the failure message of the phase carries them).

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

Each phase begins by removing only its own partial output, so a rerun repeats it from its start. `MICOLD_LOCAL_MIGRATE_STOP_AFTER=<phase>` exits 75 once that phase is recorded (the new cluster is kept; a rerun resumes in it).

| Phase | Work | Check before recording | Old data touched |
|---|---|---|---|
| `preflight` | classify; list `daemon-<i>`; host `df` of the data directory is printed; tools (`kubectl`, `kind`, `helm`, `openssl`, `node`) present; the helper image loadable (above) | every tool present, the old paths exist, the image available | no |
| `quiesced` | old cluster running: scale the old `deployment` and `statefulset` to zero and wait until their pods are gone; stopped node: nothing (it is not started). Then `kind delete cluster micold-local` and create the new `micold-local` from `deploy/kind/local.yaml` with the same data mount (the install keeps it as its cluster), the namespace `micold-migrate`, the helper image loaded; a `digest` Job writes `migration/old.digest` through the read-only mount | digest written for every old path | workloads stopped only; the old cluster (not its data) deleted |
| `copied` | a `space` Job first: `du` of the old paths that will be copied and `df` of the mount; then one `copy` Job: for each `i` below `MICOLD_LOCAL_DAEMONS` with an old `daemon-<i>`, `cp -a` into `daemon-pvc-<i>`; `orchestrator/` into `orchestrator-pvc/`; a sentinel `.carrying` marks a partial copy of ours and is the only thing a rerun may clear | free space at least 1.25 times the sizes of the old paths that will be copied plus 256 MiB, else `migration: not enough free space in <data>: need <n> MiB, have <m> MiB` and what to free (exit 1); every old path readable; the file listing (path, size, mode, uid) and every file's SHA-256 of source and copy equal | no (read-only mount) |
| `dumped` | a `copy-pg` Job (UID 0) copies `postgres/` to `migration/pgdata-copy/` and then `chown -R 70:70`s the copy and `chmod 0770`s `migration/` with group 70 (`chgrp 70`), so the UID 70 `dump` Job can write `pgdata-copy` and `dump.sql` there (the host creates `migration/` 0700 as the host user, which UID 70 cannot enter); a `dump` Job (UID 70, the helper image) starts Postgres on the copy (socket only), `pg_dump --no-owner --no-privileges` the application database to `migration/dump.sql` (0600), runs the table digests and the `expected.json` queries, loads the dump into an empty database of the same Postgres and compares the digests, and stops it; a `clean-pg` Job removes the copy | `dump.sql` loads into an empty database and the table digests equal | no |
| `restored` | the normal install continues in the same cluster: operator, Secrets, the release at `daemons.count=0`, CloudNativePG Ready; the orchestrator is scaled to zero; a `restore` Job (namespace `micold`) connects **as `app`** (the owner of database `app`, so `CREATE SCHEMA public` makes the schema and every restored object `app`'s; `--no-owner` objects belong to the connecting role) and runs `DROP SCHEMA public CASCADE; CREATE SCHEMA public;` then `psql -v ON_ERROR_STOP=1 --single-transaction -f dump.sql`, then the table digests | digests equal `dumped`'s; a rerun first deletes prior restore and row-delete Jobs in `micold` by label before creating them; no object of schema `public` is owned by a role other than `app` (`pg_class`, `pg_namespace`) | no |
| `enrolled` | the orchestrator is scaled back to one; tokens minted bound to every `local-<i>` below the count (carried or new), `helm upgrade` to `daemons.count=N`; wait until every daemon pod is Ready and `daemon_details` lists it online | every carried daemon online; the orchestrator, running as `app`, wrote its token and daemon rows into the restored database (the write-as-`app` check: `daemon_details` lists the new enrollments, which only a successful write produces) | no |
| `verified` | `local-stack-verify.mjs`: the project, session and daemon lists equal `expected.json` (same ids and titles; an ended session keeps its state; a session that was running shows as a session does after a daemon restart: not resumed, startable again); the marker rows (every restored table digest) present; each carried daemon's `home/` sign-in files present in its pod; a `digest` Job recomputes `old.digest` through the read-only mount; the restore and row-delete Jobs in `micold` are deleted by label; the namespace `micold-migrate` is deleted | all of these | no (digest compared) |

Order within `up`: `preflight` runs before any change; `quiesced` and `copied`, `dumped` need only the new cluster (no operator, no release), so the interruption tests M6 stop at each boundary cheaply; `restored`, `enrolled`, `verified` run inside the normal install. After `verified`, `up` goes on to the summary.
A rerun before `quiesced` is recorded treats any existing `micold-local` cluster as the old one (it is scaled down, deleted and replaced); from `quiesced` on, the cluster is ours and is kept.

## Failure (FR-026)

Any check that fails after `quiesced` started (or an INT or TERM before `verified`; not the exit 75 of the stop hook): print `local-stack: migration failed at <phase>: <check>: <detail>` and `what to do: <step>` (free space: free `<n>` MiB; unreadable path: fix its permissions or run the previous commit's script;
digest mismatch: nothing was changed in the old directories, rerun, or open an issue with the printed digests), then **delete the kind cluster `micold-local`** (`kind delete cluster`; the data directory stays and no old path is touched), exit 1, record nothing for that phase.
Deleting the new-topology cluster is what lets the previous script work: it reuses a cluster named `micold-local` when one exists and would `helm upgrade` its sidecar values over the pod release, so none may be left; with the cluster gone it recreates one from the old directories, exactly as after a `down`.
A failure in `preflight` happens before the old cluster is touched and deletes nothing. If `kind delete cluster` itself fails the message says so and the exact command to run before the previous script. The rerun of the new `up` recreates the cluster and resumes at the phase after the recorded one.

## Resume and idempotence (FR-023)

- A rerun starts at the phase after the recorded one. Repeating a recorded phase's check is allowed and changes nothing.
- `verified` is terminal: no later run copies, dumps or restores; state written after it (a new project, a new session) is never overwritten. A second run changes no file of the data directory except what a normal reuse changes (restarts, the one-time link).
- A seeded stop after any phase and a rerun end in the same state as an uninterrupted run (no duplicated or missing row: the restore replaces the schema, it never appends).
- The new stack is not shown (no summary, no link) until `verified`.

## Different daemon counts (FR-024)

- More old directories than `MICOLD_LOCAL_DAEMONS`: the extra `daemon-<i>` is not copied and not touched; the whole database is restored, so its sessions and projects are present and its daemon is listed offline until it comes over; the summary names it. The old database is untouched either way.
- The count is raised after `verified`: `up` carries each newly in-range ordinal that has an old directory (phases `copied` and `enrolled` for that ordinal only, recorded in `migration/carried`, the `copy` Job run in the running cluster), then its verification; the state stays `verified`.
- Fewer old directories than the count: the missing ordinals get empty `daemon-pvc-<i>` and enroll as new daemons; the summary says so.

## Daemon identity (R9)

The carried `daemons`, `projects` and `sessions` rows name `local-<i>`; the pod announces `local-<i>` with a certificate for that id after enrolling with a token bound to it. If the orchestrator refuses a certificate-linked daemon id that
a socket link registered, the migration deletes that one `daemons` row in the new database (as `app`, in a `restore`-style Job in namespace `micold`) before `enrolled`, never in the old one; M4 shows which applies.

## Removal (FR-027)

`remove-old-layout --yes` as in [cli.md](cli.md): requires `migration/state` = `verified` and nothing else (no digest or presence comparison); removes `postgres/`, `postgres-password`, `orchestrator/`, `daemon-<i>/` and `migration/pgdata-copy` if any, nothing more; the new layout and the running stack are untouched; a second call finds nothing and exits 0.
After it a `both` directory classifies as `new`.
