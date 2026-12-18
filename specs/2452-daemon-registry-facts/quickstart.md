# Quickstart: validating daemon registry facts

1. Core: `cargo test -p micold-core facts start_gate registry` (builder, clamps, drift test against `decide`, `link_live`).
2. Daemon unit: `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::facts orchestrator_link`.
3. e2e: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_facts` (a real daemon and fakes on the real link; cases 1 to 7 of plan.md Test strategy), and `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator_dial` for US2.6 (scripted orchestrator without the capability).
4. Expected: every scenario of [spec.md](spec.md) has a passing test; the e2e fails on `main` (no `ClientMsg::DaemonFacts`, no probe).
