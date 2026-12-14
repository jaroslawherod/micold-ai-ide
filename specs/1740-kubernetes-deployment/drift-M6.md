# Plan drift, M6

`plan-drift.sh` reports UNPLANNED and MISSING paths for M6. None is a gap.

| Path | Why |
|---|---|
| `deploy/examples/compose/daemon.toml` (UNPLANNED) | T050's orchestrator needs a config file with `[database] url_file`; `.env.example` is T050's, `.gitignore` there keeps `secrets/`, `data/` and `.env` out |
| `deploy/examples/compose/.env.example` (UNPLANNED, T050 names it without its directory), `.gitignore` (UNPLANNED, root) | the repository ignores `.env*`; the root `.gitignore` gains `!.env.example` so T050's file can be committed |
| `deploy/examples/compose/.gitignore` (UNPLANNED) | keeps a copied example's `secrets/`, `data/` and `.env` out of git |
| `scripts/tests/compose-example.test.sh` (UNPLANNED) | render-free shape checks (pinned Postgres equals the chart's, secrets as files); T049's `e2e-compose.sh` skips without docker |
| `scripts/ci-complete-verdict.sh`, `scripts/tests/ci-complete-verdict.test.sh` (UNPLANNED) | the new `compose-example` job joins `ci complete` as an on-demand e2e job |
| `scripts/ci-plan-miss.sh` (UNPLANNED) | maps the job name to the `kube` group, as for the M5 jobs |
| `docs/development/kube-e2e.md` (UNPLANNED) | lists the new job beside the kind jobs |
| `docs/SUMMARY.md` (MISSING) | T053's links to both pages already exist (T055, orchestrator-storage) |
| `quickstart.md` (MISSING) | T054 runs section A; no file change needed |

The orchestrator service has no container healthcheck: the distroless image has no shell or curl, so `/readyz` is polled from the host by `scripts/e2e-compose.sh`.
