VERDICT: CHANGES
F1 [MAJOR] specs/2657-local-stack-prod-chart/autopilot.yml (tasks:) — no Gates run / Gates excluded for T020..T027 (nor T001..T019); no tdd/cycle-log.md, so red-before-green is not recorded
   Evidence: the ledger `tasks:` list holds only SPEC and PLAN; `ls specs/2657-local-stack-prod-chart/tdd` -> No such file
   Fix: add per-task gate entries (run with result, or excluded with reason) and a tdd/cycle-log.md showing red then green (commits 61166a54e red, fca2810ef green are the evidence).
F2 [MAJOR] plan-drift M2 — UNPLANNED/MISSING paths with no drift-M2.md
   Evidence: plan-drift.sh prints 40 UNPLANNED (incl. T022's own scripts/local-stack-verify.mjs and its test) and MISSING ci/local.yaml; no specs/2657-local-stack-prod-chart/drift-M2.md
   Fix: write drift-M2.md recording each M2-owned path with a reason (ci/local.yaml renamed to local-sidecar.yaml per T025; verify.mjs/test belong to T022; M1 files are M1's) or update the task lines to name them.
F3 [MINOR] scripts/tests/local-stack-migrate.test.sh:93 — the stub `base` PATH links `rm` via `type -P`; in this container that resolves to a refusing rm-guard shim, so 36 cases FAIL here ("rm: command not found")
   Evidence: `bash scripts/tests/local-stack-migrate.test.sh` -> "local-stack-migrate: 36 failed" (37 ok); I did not work around the guard (auto mode refused a PATH override), so the S5 pass is unconfirmed locally
   Fix: none required for CI; re-run in an environment with a real rm to confirm S5 green.
F4 [MINOR] scripts/e2e-kind-upgrade.sh (m9) — `grep -c 'migrate_remove_old' scripts/local-stack-kind.sh = 1` is a brittle proxy for "up/down never remove"
   Evidence: `[ "$(grep -c 'migrate_remove_old' "$ROOT/scripts/local-stack-kind.sh")" = 1 ]`
   Fix: also assert the removal is only reachable under `CMD = remove-old-layout` (already true at kind.sh:162), or drop the grep.

Checks run: e2e-inventory.test.sh ok, e2e-images.test.sh ok (34), local-stack-verify.test.mjs 1 pass 0 fail. e2e-kind-upgrade.sh not run (no kind/docker); read against rows S5, M1..M9: all ten rows have a run_check and a registry row, no `pending M2` remains, ci.yml matrix has `upgrade` with fetch-depth 0 and 60 min. Job templates: 9 `# job:` blocks, 8 readOnly mounts. remove-old-layout wired (local-stack.sh, kind.sh, mise.toml). No todo!/dbg!/TODO in the M2 files.
