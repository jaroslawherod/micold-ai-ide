# Quickstart: validating daemon registry facts

1. Core: `cargo test -p micold-core facts start_gate registry` (builder, clamps, drift test against `decide`, `link_live`).
2. Daemon unit: `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::facts orchestrator_link`.
3. e2e: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_facts` (a real daemon and fakes on the real link; cases 1 to 7 of plan.md Test strategy), and `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator_dial` for US2.6 (scripted orchestrator without the capability).
4. Expected: every scenario of [spec.md](spec.md) has a passing test; the e2e fails on `main` (no `ClientMsg::DaemonFacts`, no probe).

## Results (close unit, 2026-12-18, on `main` at 82c0d8e30)

1. `cargo test -p micold-core --lib facts`: 11 passed; `-- start_gate registry`: 80 passed.
2. `cargo test -p micold-daemon --lib -- orchestrator::facts orchestrator_link`: 22 passed.
3. `--test orchestrator ws_facts`: 7 passed; `--test orchestrator_dial`: 28 passed (includes the no-capability case, US2.6).
4. Every scenario of spec.md has a passing test. The "fails on main" half was shown by the red runs in the ledger (T011, T012).

Link protocol doc check (T020): `grep -rn "migration/1" docs` finds nothing and `docs/daemon.md` names single capabilities in prose without a list, so `daemon-facts/1` needs no doc entry.
