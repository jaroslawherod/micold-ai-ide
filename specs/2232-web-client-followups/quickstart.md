# Quickstart: verifying #2232

## A. Automated (mock e2e, `apps/client`)

Per milestone, the failing tests first (FR-009), then green on chromium, firefox, webkit:

- M1: Rust `cargo test -p micold-core` (content, turn) and the daemon `structured_session` idle-exit test; Jest `spawnTree`; e2e: idle CLI exit and refused background call show ended/error, a second session unaffected, a successful background call still running.
- M2: e2e terminal-opening (type while opening: delivered in order, or the unsent note; failed open shows both); phone e2e at 390 px (pick, then close by pick, Escape, backdrop; the New session dialog shows the picked worktree; above 600 px unchanged); Settings drawer at desktop and 390 px opens a session.
- M3: e2e Alt+N with no daemon (toast, no dialog, no session created); `?` and Alt+N typed in xterm reach the terminal; RTL positions under `dir=rtl`.
- M4: md3 spec 3 runs, latency test 10 runs `--runInBand`, value-assertion tests; T125 and M4a verdict recorded.

## B. Manual

SC-002 steps live in `specs/2206-structured-auto-permission-mode/quickstart.md` section B (M4).
Visual pass in `pl` and `en` for the new strings (`terminal.inputUnsent`, the spawn-run error and exited labels, and any other key added under FR-012).
