# Data model: Local kind stack runs 2 daemons with bounded resources (#2317)

No Rust type, wire message or database table changes. The entities are chart values, rendered
containers and host directories.

## Daemon count

| Field | Source | Rule |
|---|---|---|
| `N` | `MICOLD_LOCAL_DAEMONS` (kind mode) | unset or empty: 2; else `^[1-9][0-9]*$` and at most 8, otherwise refused before any cluster change (R3) |
| `daemons.count` | chart value | `ci/local.yaml`: 2; chart default: 0; schema: integer 0..8; the script installs `--set daemons.count=N` |

## Daemon container (one per index `i` in `0 .. N-1`)

| Field | Value | Where |
|---|---|---|
| index | `i` | `until daemons.count` |
| container | `daemon-<i>` | `templates/deployment.yaml` |
| init container | `seed-<i>`; `SEED_DEMO=1` only when `i = 0` and `daemons.demo` (R5) | same |
| daemon name and id | `local-<i>` (`SEED_NAME`) | `files/seed-catalog.sh` writes `daemon.toml` |
| data volume | `daemon-<i>`: `hostPath /var/micold-local/daemon-<i>` (local stack) | `micold.daemonMount`, `micold.hostData` |
| directory in container | `/var/lib/micold-daemon` (own volume) or `/var/lib/micold-daemons/daemon-<i>` (PVC) | `micold.daemonDir` |
| `HOME` | `<directory>/home` | sidecar env |
| `/tmp` | `emptyDir` `tmp-daemon-<i>` | own endpoint socket |
| resources | `daemons.resources`, verbatim | new: sidecar only |

Invariants: no two daemon containers mount the same data directory; `daemons.resources` appears in
`daemon-<i>` containers and in no other container of the pod.

## Daemon resources (`daemons.resources`)

| Key | Default | Type |
|---|---|---|
| `requests.cpu` | `500m` | quantity (string or number) |
| `requests.memory` | `512Mi` | quantity |
| `limits.cpu` | `"4"` | quantity |
| `limits.memory` | `6Gi` | quantity |

Shape: an object with optional `requests` and `limits` maps (no other key). A values file merges
key by key into the default; `null` removes a key.

## Host data directory (`MICOLD_LOCAL_DATA_DIR`, 0700)

```text
<data>/
├── postgres/          0777
├── orchestrator/      0777
├── daemon-0/          0777   created if missing; kept as is if present
├── daemon-1/          0777   created if missing (N >= 2)
├── daemon-<i>/        0777   for every i < N; a directory with i >= N is left untouched
└── postgres-password  0600
```

## State transitions

- Count raised (1 to 2): `daemon-1/` created, `seed-1` writes an empty catalog and `daemon.toml`,
  `local-1` registers and comes online; `local-0` keeps its catalog and sign-in.
- Count lowered (3 to 2): container `daemon-2` is no longer rendered; `daemon-2/` stays on disk;
  `local-2` stays registered and shows offline.
