# TDD cycle log: 2317 M1 (T001-T012)

No `tdd/test-list.md` was planned for this feature: tasks.md orders each test task before the change
it drives, so each test task is one behaviour. Red and green runs are on this branch in one session,
the test written and run before its change. Base: `f1e1827eb` (origin/main after the design PR).

**Local environment.** Port 8730 is held on the run host and its `/tmp` is setgid, so
`scripts/tests/local-stack-kind.test.sh` runs from a scratch mirror of the worktree whose
`local-stack.sh` port probe (`in_use`) is stubbed to "free", with a non-setgid `TMPDIR`; everything
else is the worktree's code. helm is the pinned one from `scripts/install-kube-tools.sh helm`.
PyYAML is not installed on the run host, so `scripts/tests/chart-local.test.sh` cannot run its
Python checks here: T002/T003's red is shown on the `helm template` output they parse, and CI's
chart job runs the test itself.

## T001 baseline (before any change)

| Suite | Result |
|---|---|
| chart-local.test.sh | not runnable here (no PyYAML: `ModuleNotFoundError: No module named 'yaml'`); CI |
| local-stack-kind.test.sh (mirror) | 55 ok, exit 0 |
| local-stack-doctor.test.sh | exit 0 |
| local-stack-session-probe.test.sh | 39 ok, exit 0 |

## Cycles

| Task | Test | Red (before the change) | Change | Green |
|---|---|---|---|---|
| T002 | chart-local.test.sh PY8 "ci/local.yaml: daemon-0 and daemon-1, …" | `helm template -f ci/local.yaml`: no `daemon-1` anywhere (0 matches); containers `seed-0`, `daemon-0` only | T007 `daemons.count: 2` | render has `seed-0 seed-1 daemon-0 daemon-1`, hostPaths `/var/micold-local/daemon-0`, `/var/micold-local/daemon-1`; each daemon mounts its own `daemon-<i>` at `/var/lib/micold-daemon`, HOME `/var/lib/micold-daemon/home` |
| T003 | chart-local.test.sh PY7 "daemons.demo=true sets SEED_DEMO on seed-0 only" | `helm template -f ci/local.yaml --set daemons.count=2 --set daemons.demo=true`: `name: SEED_DEMO` 2 times (seed-0 and seed-1) | T008 `and $.Values.daemons.demo (eq $i 0)` | `name: SEED_DEMO` once, in `seed-0` |
| T004 | local-stack-kind.test.sh "daemon-0 and daemon-1 exist with mode 0777 when kind is called", "a one-daemon data directory keeps daemon-0's files and gains daemon-1" | `FAIL  daemon-0 and daemon-1 exist with mode 0777 when kind is called: has "$l.daemon-dirs" "$data/daemon-1 777"`; `FAIL  a one-daemon data directory keeps daemon-0's files and gains daemon-1: [ -d "$tmp/one/daemon-1" ]` (exit 3) | T009 `DAEMONS=2`, `daemon-0..daemon-<DAEMONS-1>` | 57 ok, exit 0 |
| T005 | local-stack-session-probe.test.sh "works on local-0 when local-1 is listed first" | `FAIL  daemon picked: list_providers local-1` (exit 1) | T010 find `(d.name ?? d.id) === "local-0"` | 40 ok, exit 0 |
| T006 | CI `local-stack-kind` job (`scripts/local-stack-kind-live.sh`) | needs kind and a container runtime: not runnable here; `bash -n` and `node --check` of its script pass | `both_daemons` waits for `local-0`/`local-1` in Postgres and online in `list_daemons`; `daemons_before >= 2`; data check covers `daemon-1` | CI |

Refactor: T004's test merges its `-d` and `stat` checks into one condition (no stderr from `stat` on a
missing directory). T011/T012 are docs.
