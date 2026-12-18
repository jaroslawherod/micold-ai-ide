# TDD cycle log, #2657 M2

| Behaviour | Red | Green |
|---|---|---|
| S5 carry-over cases (T020): phase order, stop/resume per phase, failure per phase deletes the new cluster, space check, daemon count, remove-old-layout | 61166a54e `test(2657): M2 carry-over cases (S5) ... red first` (suite fails: no `scripts/lib/local-stack-migrate.sh`) | fca2810ef (T021-T025) |
| verify script lists equal expected.json (T022) | 61166a54e `scripts/tests/local-stack-verify.test.mjs` (no `local-stack-verify.mjs`) | fca2810ef |
| A failure at verified rolls the state back to dumped; a rerun restores again (review A F1) | the existing case asserted `state enrolled` (the bug); the new rerun case expects `mig-restore mig-digest` and fails against the old `migrate_on_exit` | this fix commit |
| The copy Job names a file its owner cannot read though it runs as root (review A F2) | new template case fails on the old template (no per-file `-perm -u=r` test) | this fix commit |

The shell suite cannot run in the cloud thread (rm-guard shim); CI runs it.
