VERDICT: CLEAN
F1 [MINOR] scripts/lib/local-stack-migrate-jobs.yaml:~101 (copy Job) — `printf 'UNREADABLE %s\n' $bad` is unquoted, so a path with spaces or glob characters prints split (or glob-expanded); the exit 4 is unaffected.
   Evidence: `bad="$(find ... | head -5)"` holds newline-separated paths; `$bad` word-splits.
   Fix: `printf '%s\n' "$bad" | sed 's/^/UNREADABLE /'; exit 4` (the static test greps `UNREADABLE %s`, so update it too).

Checked, no finding:
- Old directories: Postgres files are 0600 and dirs 0700, so u+r is set. Symlinks and the ordinary daemon files are excluded or readable. Only a file the old owner could not read is rejected, and the old stack could not read it either. The check applies to the daemon and orchestrator copies, not to copy-pg.
- Rollback: `migrate_on_exit` writes `dumped` atomically only after `kind delete cluster` succeeds, and only when `mig_done restored`. That covers restored, enrolled and verified. `dump.sql` and `expected.json` stay under `migration/`. A rerun skips quiesced, copied and dumped, then restores, enrolls and verifies. A failed cluster delete keeps the old state, which is correct.
- Declined reasons (A F3, A F4, B F3, B F4) stand. They are MINOR and have a stated reason.
- Ledger rows T020-T027, `tdd/cycle-log.md` and `drift-M2.md` exist and are consistent.
- The e2e helpers `new_up`, `state`, `stop_stack` and `LOG` exist.
- Verify: `bash -n` on the three touched scripts is OK. `node --test scripts/tests/local-stack-verify.test.mjs` passes (1 of 1). `bash scripts/tests/e2e-inventory.test.sh` passes. I did not run the migrate shell suite or the kind e2e, because `rm` is an rm-guard shim here, so the new rerun cases are unverified until CI.
