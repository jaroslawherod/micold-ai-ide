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

# TDD cycle log: 2317 M2 (T013-T023)

**Local environment.** As in M1: helm and kubeconform are the pinned ones from
`scripts/install-kube-tools.sh` (into a scratch directory), PyYAML is not installed, so
`chart-local.test.sh`'s Python checks (`bounded`, PY9) run in CI's chart job; their red is shown on
the `helm template` output they parse, and the heredoc compiles (`python3 -m py_compile`). The
schema check (T015) is shell only and ran here. Port 8730 is held on the run host, so
`local-stack-kind.test.sh` stops at `local-stack.sh` `check_ports` (file not changed by M2); CI runs it.

## Cycles

| Task | Test | Red (before the change) | Change | Green |
|---|---|---|---|---|
| T013 | chart-local.test.sh `bounded` "ci/local.yaml: daemon-0 and daemon-1 bounded …", "daemons.count=3: all three daemons bounded" | `helm template -f ci/local.yaml` and `--set daemons.count=3`: `resources:` 0 matches in the whole render | T018 values, T020 template | 2 (local) and 3 (count=3) container `resources:` blocks, each `limits: cpu: "4", memory: 6Gi; requests: cpu: 500m, memory: 512Mi`; CI runs the Python check |
| T014 | `bounded` "daemons.resources values replace the defaults on every daemon" | same render: no `resources` | T018, T020 | `--set-string daemons.resources.limits.cpu=2 --set daemons.resources.requests.memory=1Gi`: `cpu: "2"`, `memory: 6Gi`, `cpu: 500m`, `memory: 1Gi` |
| T015 | "daemons.resources.cpu=4 refused by the values schema" (greps `daemons/resources`) | `- at '/daemons': additional properties 'resources' not allowed` (refused, but for the whole key, so the test's grep fails) | T019 schema | `- at '/daemons/resources': additional properties 'cpu' not allowed`; `ok    daemons.resources.cpu=4 refused by the values schema` |
| T016 | `bounded` "ci/tokens.yaml: three daemons, each bounded …" | `helm template -f ci/e2e.yaml -f ci/tokens.yaml`: `resources:` only on the PVC and the Postgres volumeClaimTemplate | T018, T020 | 3 daemon `resources:` blocks with the defaults; PVC/claim template unchanged (not containers) |
| T017 | `local-stack-kind-live.sh` daemon-resources check after the first up | needs kind: the check's `awk` over an unbounded pod's jsonpath lines (`daemon-0    `) exits 1; over bounded lines exits 0 | T018, T020 | CI `local-stack-kind` job |

T021/T022 are docs. T023: `scripts/chart-check.sh` exit 0 (`chart-check: ok (11 values set(s))`);
`local-stack-doctor.test.sh` exit 0, `local-stack-session-probe.test.sh` 40 ok, exit 0;
`chart-local.test.sh` shell checks ok, Python checks CI; `local-stack-kind.test.sh` CI (port, above).
`--set daemons.resources.limits.memory=null` removes that key; `daemons.resources=null` renders none.
Refactor: none needed (one `bounded` helper serves T013, T014 and T016).
