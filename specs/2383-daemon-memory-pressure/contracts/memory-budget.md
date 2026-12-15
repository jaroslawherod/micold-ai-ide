# Contract: the memory budget formula

One formula, two implementations (bash: `scripts/lib/memory.sh`; Rust: `micold-core/src/memory.rs`),
one fixture table: `crates/micold-core/tests/fixtures/memory-budget.json`, created in M1. Both test
suites iterate every row, so a change to one side fails the other.

| Quantity | Formula (MiB) |
|---|---|
| limit | v2 `memory.max`, else v1 `memory.limit_in_bytes`, else `MemTotal`; `max` or at least 2^62 is unlimited |
| reclaimable | `inactive_file`, else `max(0, file - active_file)` |
| available | `max(0, limit - current + reclaimable)` |
| threshold | `max(1536, floor(limit * 15 / 100))` |
| cap | `max(1, floor((limit - reserve) / per_unit))`, reserve and per_unit default 1536 |
| jobs | `clamp(floor((limit - reserve) / per_job), 1, nproc)`, per_job default 1024 |
| used percent | `floor(current * 100 / limit)` |

Row shape: `{"name", "files": {"memory.max": "...", "memory.current": "...", "memory.stat": "..."}, "nproc", "expect": {"limit", "available", "threshold", "cap", "jobs", "gate": "PASS|FAIL"}}`.
Rows include: 6 GiB with 5.5 GiB used and 0.2 GiB reclaimable (FAIL), 2 GiB used (PASS), `max`,
v1 only, 2^62 limit, 32 GiB (threshold 4915), 2 GiB cap 1, 64 GiB with 16 cores (jobs 16), exactly
at threshold (PASS), one under (FAIL), malformed and empty files (FAIL unreadable).
