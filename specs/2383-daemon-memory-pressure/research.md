# Research: daemon memory pressure (#2383)

Each decision lists what was rejected. File and symbol names were checked against this worktree.

## D1. Effective memory limit and available memory

**Decision**: limit = cgroup v2 `memory.max`, else v1 `memory.limit_in_bytes`, else `MemTotal`
(`max` and values at or above 2^62 are unlimited). Available = limit - `memory.current` +
reclaimable, where reclaimable = `inactive_file` from `memory.stat` (v1: `total_inactive_file`).
When a stat file lacks `inactive_file`, reclaimable is `file - active_file`, clamped to 0.

**Why**: `inactive_file` is what the kernel reclaims first under pressure; `active_file` may still
be hot. It is the number container runtimes use for "working set" (`memory.current - inactive_file`).
The existing gate reads host `MemAvailable`, which a 6 GiB cgroup on a 64 GiB host never lowers.

**Rejected**: `memory.current` alone (counts page cache, so a healthy host after a build looks full
and the gate refuses forever); `memory.pressure` PSI (no direct MiB figure, not on v1); including
`active_file` (overstates what is free).

## D2. Threshold and fail-closed rules

**Decision**: threshold = `max(1536 MiB, 15% of limit)`. Explicit `--min-mem-mib` wins.
`AUTOPILOT_SUP_MEM_MIB` still overrides computed available (test hook). The cgroup root is
`AUTOPILOT_SUP_CGROUP_DIR` (default `/sys/fs/cgroup`) so tests use a fake dir. Any unreadable,
empty or non-numeric value prints `FAIL memory: unreadable <file>` and exits 1. macOS: limit
`hw.memsize`, used from `vm_stat`, no cgroup.

**Rejected**: fail-open on unreadable (the incident is exactly a silent pass); a threshold of 4096
MiB fixed (spec assumption replaces it, 4096 is 67% of a 6 GiB cgroup).

## D3. `cap` and where it lives

**Decision**: `supervisor.sh cap [--limit-mib N] [--reserve-mib N] [--per-unit-mib N]` prints
`max(1, floor((limit - reserve) / per_unit))`, environment `AUTOPILOT_SUP_RESERVE_MIB` and
`AUTOPILOT_SUP_PER_UNIT_MIB`, defaults 1536 and 1536 (M2 replaces the per-unit default with the
measured peak). `orchestrator-bot/SKILL.md` calls it and keeps "unless the user names a cap".

**Rejected**: a computed cap inside `gate` (gate answers one start, cap answers how many to queue;
the skill needs the number before any start).

## D4. Auto-resume: who resumes and how it relates to feature 010

**Facts found**: feature 010 (FR-006a/b, `data-model.md` L4) presents sessions that were running as
`InterruptedResumable` and never relaunches them (`server.rs:385`,
`Catalog::present_interrupted_resumable`). Separately, `docs/daemon.md` ("Sessions are supervised")
restarts a session whose process crashes, three attempts then `Failed`
(`MAX_RESTART_ATTEMPTS`, `Session::on_unexpected_exit`). The daemon owns the processes; it is the
only code that can call `DaemonState::start_session_gated`, and the only code that sees its own
cgroup.

**Decision**: the daemon runs a startup resume sweep (`micold-daemon/src/resume.rs`) right after
`present_interrupted_resumable_at_startup`. A pure planner in `micold-core` decides the order and
the throttle; the daemon executes it. The "run record" is fields on `StoredSession`, persisted by the
same path as every other per-session field, so it is whichever store the deployment already uses
(constitution II: durable session state is not a new file). Switch `auto_resume_on_restart` (daemon
config, default on) restores feature 010's behaviour. `docs/daemon.md` gets the new rule.

**Rejected**: an external orchestrator process doing the resume (the hub has no process control over
daemon sessions and the spec's own scenario 1 needs it without any hub); marking every
`InterruptedResumable` session resumable by default without a record of "was running" (resumes
sessions the user parked: scenario 2 forbids it).

## D5. Build jobs

**Decision**: `build-lock.sh` exports `CARGO_BUILD_JOBS` when unset: `floor((limit - 1536) / 1024)`
clamped to `[1, nproc]`, using the same limit reader as D1 (sourced from one shared shell snippet
`scripts/lib/memory.sh`, used by `supervisor.sh` and `build-lock.sh`). M2 replaces the 1024 MiB per
job figure with the measured one. Linker and debuginfo: keep lld with capped threads and
`line-tables-only`; M2 records the measured linker peak and changes the profile only if the number
says so.

**Rejected**: lowering `[build] jobs = 4` in `.cargo/config.toml` (a static value cannot follow
host size; the env var wins over it); switching to `mold` without a measurement.

## D6. Daemon protection (Part C)

**Decision**: documentation and example unit text only, in `shared-build.md`: `MemoryHigh` about 85%
of `MemoryMax`, daemon `OOMScoreAdjust=-500` (negative or zero), builds in a `memory.max` sub-cgroup.
The repo ships no unit file. The wrapper's sub-cgroup step lands in M6, best effort.

**Rejected**: shipping a unit file (deployments differ, spec Assumptions say not in this repo).

## D7. Resume attempt counter: when it resets (the deferred item)

**Decision**: a startup resume counts one attempt in `RunRecord.resume_attempts`, persisted with the
session. The counter:

- **increments** when the startup sweep launches the session;
- **resets to 0** when the resumed process has stayed up for `RESTART_STABLE_AFTER` (the existing
  constant in `micold-core/src/session.rs`, 10 s, checked at `catalog.rs:2243` where the in-run
  crash-loop counter clears, so there is one definition of "recovered"), when the process exits cleanly, and when the
  user starts, stops or dismisses the session;
- **does not reset on a daemon restart**, which is the case it exists for: a session that dies
  again at once takes the daemon (or itself) down, and a counter held in memory would start from 0
  on every restart;
- **bound**: exactly 3 launches (`MAX_RESTART_ATTEMPTS`, overridable by config `resume_max_attempts`); the
  4th restart finds `resume_attempts >= max` and settles the session `Failed` with the reason `Gave up after 3 resume
  attempts after daemon restarts.`, shown by the existing failed rendering.

The in-run crash-loop counter (`Restarting { attempts }`, in memory) and the resume counter are
different budgets: the first covers a process that exits while the daemon lives, the second covers
daemon restarts. A session that a startup resume brings up and that then crashes follows the
in-run budget; both must be exhausted before it settles for good, which is acceptable and bounded.

**Known limit** (stated in the docs): a session that survives 10 s and then dies together with the
daemon, repeatedly over minutes, resets the counter each time. That cycle is slow (minutes), and the
gate and cap of M1 throttle what it can restart; the bound targets immediate death loops, the case
US4 scenario 5 names.

**Rejected**: a time-windowed "3 per hour" counter (a second definition of recovered, a clock in the
record, harder to test); reset on daemon start (defeats the bound); reset only on user action (a
healthy session that resumed once would count against the next unrelated restart).

## D8. Where the memory state is served (the spec leaves this to the plan)

**Decision**: the daemon serves it over its existing wire protocol: a `MemorySnapshot` pushed on
every sample that changed state and returned for a request, carried to the client through the
orchestrator's existing daemon-message relay and the generated client API types. The orchestrator
ops listener (`/healthz`, `/readyz`, `crates/micold-daemon/src/orchestrator/ops.rs`) is not
changed.

**Why**: the number that matters is the daemon's own cgroup, and the orchestrator is a separate
process that may run on a different host and cgroup, so its `/healthz` would report the wrong
limit. The client already has a daemon connection and consumes generated types (Principle V); a new
HTTP listener would add a port to a daemon that has loopback-only listeners today (`hooks.rs`,
`mcp`). The spec's Assumption (ops listener as default) holds only "unless the plan finds a better
fit"; this is that finding.

**Rejected**: orchestrator `/memoryz` (wrong cgroup); a new daemon HTTP listener (new port, new
auth question); reading `memory.current` from the client (browsers cannot).

## D9. oom_score_adj of build children

**Decision**: `build-lock.sh` and the e2e browser launcher write a positive value (500) to
`/proc/self/oom_score_adj` before `exec`, ignoring failure. A raise needs no privilege.

**Rejected**: setting it on the daemon (lowering needs `CAP_SYS_RESOURCE`; the unit file's
`OOMScoreAdjust` is the ops part, D6).

## D10. Sampling interval and OOM detection across restarts

**Decision**: interval 15 s (config `memory_sample_secs`, clamped to [1, 30], so SC-004 holds). Each
sample stores the last `oom_kill` in `<data_dir>/memory-last.json`. At startup, `oom_kill` above the
stored value sets `RunRecord.lost_to_oom` on every session that was running. If the stored counter
is above the current one (a recreated cgroup resets counters), treat as unknown: no flag, one log
line.

**Rejected**: inferring OOM from an unclean shutdown alone (a SIGKILL from anything else would show
as OOM); a lost-to-OOM flag without the counter evidence.
