# The shared target directory and build lock

`mise run` tasks go through `scripts/dev/build-lock.sh`: every worktree builds into one `target-shared/`
beside the main checkout (`--print-target-dir` shows it), one build at a time. A second build waits
(`Blocking waiting for file lock`); leave it that way, or parallel builds stall the machine. A bare `cargo` in
a worktree builds into a private directory. `MICOLD_NO_BUILD_LOCK=1` skips the lock for a one-off run.
`mise run sweep` reclaims disk.

## Keep builds cheap

Iterate with `mise run check` or one targeted test through the wrapper, naming the target so that only its test
binary is built (`-p micold-core --lib <name>` or `-p micold-core --test main <name>`), and leave the workspace
run to CI. A new file under a crate's `tests/` is a `mod` of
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
| `cargo test -p micold-core <name>`, cold, 4 jobs | 5285 MiB | 2026-12-31 | 8 GiB cgroup, 1 CPU | `python3 peak.py scripts/dev/build-lock.sh cargo test -p micold-core <name>` |
| `mise run gate` | 5200 MiB (lower bound) | 2026-12-11 | 6 GiB cgroup, 20 threads | `python3 peak.py mise run gate` |

The linker peak is small, so `rust-lld` is kept.
The debuginfo level stays `line-tables-only` (linker peak 522 MiB).

## The smallest limit that can build a test

`micold-core` is one crate, so its size sets a floor that the job count cannot lower (measured 2026-12-31, one
job): its library alone peaks at 3.1 GiB of `rustc` memory, its unit-test binary at 4.1 GiB, `cargo check` of it
at 2.2 GiB. In a cgroup limited to less than 6144 MiB the wrapper therefore refuses `cargo build`, `test`,
`nextest`, `run` and `bench` instead of letting the OOM killer end them (#3361). There:

- push and let CI run the tests;
- from 3072 MiB on, `mise run check` finds compile errors locally; below that, run only `cargo fmt --check`;
- or give the workers more memory ([size and limits](../admin-guide/kubernetes-daemons.md#size-and-limits)).

`MICOLD_BUILD_ANY_MEMORY=1` builds anyway, for example when most of the build is already cached. A host without a
cgroup limit is never refused.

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
set to the unit's limit minus 1536 MiB; under 6144 MiB the wrapper refuses to build tests there (see above).
