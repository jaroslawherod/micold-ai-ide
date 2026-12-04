# Plan drift, M2

tasks.md names files by alias: L = scripts/autopilot/supervisor-ledger.sh, R = scripts/autopilot/supervisor-recover.sh, T = scripts/tests/supervisor-recover.test.sh. These are the UNPLANNED paths plan-drift.sh reports. `supervisor.sh` (S) is only exercised by a T009 test case (its run-row parsing ignores the section); M2 does not change it, so MISSING is expected.

`scripts/tests/supervisor-recover.test.sh` (T): the M2 test file, planned as T in tasks.md; listed here by its full path so plan-drift.sh finds it recorded.
