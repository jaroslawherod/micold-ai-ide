# The shared target directory and build lock

`mise run` tasks go through `scripts/dev/build-lock.sh`: every worktree builds into one `target-shared/`
beside the main checkout (`--print-target-dir` shows it), one build at a time. A second build waits
(`Blocking waiting for file lock`); leave it that way, or parallel builds stall the machine. A bare `cargo` in
a worktree builds into a private directory. `MICOLD_NO_BUILD_LOCK=1` skips the lock for a one-off run.
`mise run sweep` reclaims disk.

## Keep builds cheap

Linking is the expensive part: use `mise run check` or `cargo test -p <crate> <test_name>` (through the
wrapper) while iterating, and leave the workspace run to CI. A new file under a crate's `tests/` is a `mod` of
`tests/main.rs`, or a `[[test]]` of its own when it changes process-global state, times a budget, needs a
container runtime, or is run by name from CI (`every_test_file_is_wired` checks this).

## Build memory

The wrapper sets `CARGO_BUILD_JOBS` from the cgroup's memory when you did not:
`clamp(floor((limit - 1536) / 1024), 1, nproc)` MiB. Measured on a 6 GiB cgroup with 20 threads by sampling
the process tree (`peak.py`, a scratch script):

| Command | Peak tree RSS | Date | Host | Measured with |
|---|---|---|---|---|
| `mise run check` | 1879 MiB | 2026-12-11 | 6 GiB cgroup, 20 threads | `python3 peak.py mise run check` |
| `mise run test-core` | 3317 MiB | 2026-12-11 | 6 GiB cgroup, 20 threads | `python3 peak.py mise run test-core` |
| `mise run gate` | 5200 MiB (lower bound) | 2026-12-11 | 6 GiB cgroup, 20 threads | `python3 peak.py mise run gate` |

The linker peak is small, so `rust-lld` is kept.
The debuginfo level stays `line-tables-only` (linker peak 522 MiB).

## Sizing

An estimate, assuming one gate peaks at about 5.5 GiB:

| Host memory | `CARGO_BUILD_JOBS` | `start_capacity` `cap` | Concurrent units beside one gate |
|---|---|---|---|
| 6 GiB | 4 | 3 | 0 (a gate alone needs about 7 GiB with the daemon) |
| 8 GiB | 6 | 4 | 1 |
| 12 GiB | 10 | 7 | 4 |
| 16 GiB | 14 | 9 | 7 |
| 32 GiB | 20 | 20 | 17 |

## Keeping the daemon alive on the host

The repository applies none of this. Give the daemon's unit a limit and let it manage sub-cgroups:

```ini
# /etc/systemd/system/micold-daemon.service.d/memory.conf
[Service]
MemoryMax=6G
MemoryHigh=5200M
OOMScoreAdjust=-200
Delegate=yes
```

To bound builds on their own, run the daemon in one child cgroup and the build in a sibling with `memory.max`
set to the unit's limit minus 1536 MiB.
