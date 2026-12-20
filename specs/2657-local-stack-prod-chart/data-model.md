# Data Model: The local stack runs the production chart

No database schema changes. This feature adds files in the host data directory, Kubernetes objects the
script and chart create, and a registry file. Each entity lists its fields, who writes it, and its
lifecycle.

## Host data directory (`MICOLD_LOCAL_DATA_DIR`, default `${XDG_DATA_HOME:-$HOME/.local/share}/micold/local-stack`)

`0700` directory. New layout (FR-006), one writer each:

| Path | Writer | Mode | Content |
|---|---|---|---|
| `layout` | script | 0600 | one line `pods-v1`; absent on an old or empty directory |
| `secrets/` | script | 0700 | `ca.key`, `ca.crt`, `link.key`, `link.crt` (all 0600; no db-password: plan D7) |
| `dumps/` | script (`down`), the dump CronJob | 1777 | `app-<UTC time>.dump` (CronJob), `app-<UTC time>-host.dump` (`down`) (`pg_dump -Fc`), newest restored at `up` on a new cluster (plan D7) |
| `orchestrator-pvc/` | orchestrator pod (PVC `micold-data`) | 0777 dir | the orchestrator's data directory (CA copy, signing key) |
| `daemon-pvc-<i>/` | daemon pod `micold-daemon-<i>` (PVC `daemon-micold-daemon-<i>`), `i` below `MICOLD_LOCAL_DAEMONS` or any earlier count | 0777 dir | `daemon.toml`, `daemon/`, `repos/`, `home/`, `run/`, `seed/`, `enrollment/` |
| `migration/` (M2) | script | 0700 | `state`, `old.digest`, `expected.json`, `dump.sql`, `pgdata-copy/` while dumping |

Old layout (the sidecar stack, read only by the migration; never written by the new script):
`postgres/`, `postgres-password`, `orchestrator/`, `daemon-<i>/`. No new path equals an old one, so the
two layouts coexist in one directory and each tells the other's files apart by path.

**Classification** (a function of the directory, before any change; [contract](contracts/data-layout-migration.md)):
`empty` (no entries but `.probe.*`), `new` (`layout` = `pods-v1`), `old` (`postgres/PG_VERSION`, or `postgres-password`, or
`daemon-<i>/daemon.toml`, present, and no `layout`), `both` (old paths and `layout`: a migration in progress or finished; the record says which), `foreign`
(anything else non-empty: refused).

`reset` removes the whole directory, both layouts, as today.

## Generated secret material

| Name | Lives in | Created | Rule |
|---|---|---|---|
| CA key and certificate | `secrets/ca.{key,crt}` and Secret `micold-ca` (`ca.key`, `ca.crt`) | first run | never regenerated while `ca.crt` is non-empty and not expired; 3650 days |
| CA fingerprint | `--set daemons.enroll.caSha256` (public) | each run | SHA-256 of the CA certificate DER |
| Link key and certificate | `secrets/link.{key,crt}` and Secret `micold-link-tls` (TLS) | first run, renewed when under 30 days remain | signed by the CA; SAN `micold-orchestrator-link`, `.micold.svc`, `.micold.svc.cluster.local`; 397 days |
| Database password | `secrets/db-password`, Secret `micold-db-bootstrap` (`kubernetes.io/basic-auth`, username `app`) | first run | 24 random bytes hex; given to CloudNativePG as `bootstrap.initdb.secret` |
| Enrollment tokens | Secret `micold-daemon-tokens` (`token-<i>`) | when a daemon needs one | one per daemon not yet enrolled, bound to `local-<i>`, TTL 3600 s; placeholder (empty) for enrolled ordinals; never on disk, never in argv |

The generated values appear only in Secrets and in files of `secrets/`. The script never echoes, logs or passes one as an argument (FR-004, SC-007).

## Kubernetes objects the local overlay adds (all from the chart or the script, nothing hand-applied by the e2e)

| Object | From | Name | Note |
|---|---|---|---|
| `PersistentVolume` | chart `hostdata-volumes.yaml` | `micold-data`, `micold-daemon-<i>`, `micold-db-1` (release-prefixed as `<fullname>-…`) | `hostPath` `<node data>/<dir>`, `Retain`, class `micold-hostdata`, `claimRef` set; capacities equal the claims' requests |
| `Secret` | script | `micold-ca`, `micold-link-tls`, `micold-db-bootstrap`, `micold-daemon-tokens` | rebuilt from `secrets/` each run |
| `Cluster` (CNPG) | chart | `micold-db` | one instance; bootstrap Secret named when `cloudnativepg.bootstrap.secret` is set |
| `StatefulSet` and headless `Service` | chart | `micold-daemon` | `daemons.count` replicas, pod `micold-daemon-<i>` = daemon `local-<i>` |
| fake GitHub | script | `fake-github` | only with `MICOLD_LOCAL_FAKES=1` (`deploy/e2e/fake-github.yaml`) |

## Chart values

New (all default off or empty; the production render with the production values is byte-identical except `ci/prod.yaml`'s added line, tested):

| Key | Default | Meaning |
|---|---|---|
| `hostData.bindClaims` | `false` | with `hostData.path`: render PersistentVolumes for the orchestrator's `-data` claim, the daemon claims and the database claim; the orchestrator's data volume is its claim (not a hostPath), and `micold.persistent` is true |
| `cloudnativepg.bootstrap.secret` | `""` | name of a basic-auth Secret passed as `bootstrap.initdb.secret` |

Meaning unchanged: `hostData.path` alone still means the sidecar hostPath volumes (the previous release's behaviour, kept until #2492 M5b).
Exact keys per FR-002 group: [contracts/chart-values.md](contracts/chart-values.md).

## Migration record (M2)

`migration/state`: one word, the last completed phase. Values and order: `preflight` → `quiesced` → `copied` → `dumped` → `restored` → `enrolled` → `verified`.
Absent means none started. Transitions are forward only; a run resumes at the phase after the recorded one and may repeat the recorded one's verification.

`migration/old.digest`: lines `<old path> <sha256 of the path's listing: relative path, size, mode, uid, gid, mtime, and the SHA-256 of every file's content, sorted>`, written once at `quiesced`,
compared at `verified` and by M5. `migration/expected.json`: `{"projects":[{id,name}…],"sessions":[{id,title,state}…],"daemons":[ids]}` read from the copy of the old database at `dumped`.

## Inventory registry

`scripts/e2e-inventory.txt`, one row per line: `<ID> <shard> <one line>`. IDs: S1..S5, L01..L15, P1..P8, M1..M9, B1..B3 (L15 and B1..B3 are added by this plan:
the secret scan on the local release (US1.4) and the seeded-breakage controls (SC-003)). A shard script reports `check: <ID> ok` or `check: <ID> skip <reason>`;
the registry test and the end-of-shard comparison are in [R10](research.md#r10-the-inventory-is-a-registry-the-e2e-reports-against).
