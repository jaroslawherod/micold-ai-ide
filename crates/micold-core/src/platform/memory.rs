//! The memory budget of this host or cgroup, in MiB (#2383).
//!
//! One formula, two implementations: `scripts/lib/memory.sh` and this module, tied together by the
//! rows of `tests/fixtures/memory-budget.json` (specs/2383-daemon-memory-pressure/contracts/
//! memory-budget.md). Every read fails closed: an unreadable, empty or non-numeric value is a
//! [`MemoryError`] naming the file, never a snapshot of zeros. A host with no cgroup files is
//! "unavailable" (`None` on the wire), not an error to show.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The sampling interval when nothing says otherwise.
pub const DEFAULT_SAMPLE_SECS: u64 = 15;
/// The longest sampling interval: an OOM kill is logged within this many seconds (SC-004).
pub const MAX_SAMPLE_SECS: u64 = 30;
/// Default memory kept back for the daemon and the host, in MiB (`cap` and `jobs`).
pub const DEFAULT_RESERVE_MIB: u64 = 1536;
/// Default memory one worker needs, in MiB (`cap`); a coordinator weighs half of it (2 GiB).
pub const DEFAULT_PER_UNIT_MIB: u64 = 4096;
/// Default memory one build job needs, in MiB (`jobs`).
pub const DEFAULT_PER_JOB_MIB: u64 = 1024;

/// The cumulative `memory.events` counters of a cgroup.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MemoryEvents {
    /// Times the cgroup reached its limit and an OOM kill was considered.
    pub oom: u64,
    /// Processes killed by the OOM killer.
    pub oom_kill: u64,
    /// Times usage went over `memory.max` and was throttled.
    pub max: u64,
    /// Times usage went over `memory.high`.
    pub high: u64,
}

/// The memory state of the daemon's cgroup at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MemorySnapshot {
    /// The effective limit in MiB.
    pub limit_mib: u64,
    /// `memory.current` in MiB.
    pub current_mib: u64,
    /// What the kernel can reclaim first (`inactive_file`) in MiB.
    pub reclaimable_mib: u64,
    /// `limit - current + reclaimable`, floored at 0, in MiB.
    pub available_mib: u64,
    /// `current / limit` as a whole percent, rounded down, 0 to 100.
    pub percent_used: u8,
    /// The cumulative event counters.
    pub events: MemoryEvents,
    /// When it was taken, in Unix seconds.
    pub taken_at: u64,
}

/// Why memory could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryError {
    /// A file is missing, empty or not a number: the path says which.
    Unreadable {
        /// The file that could not be read.
        file: String,
    },
    /// There is no source of memory figures on this host.
    Unavailable,
}

impl fmt::Display for MemoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable { file } => write!(f, "unreadable {file}"),
            Self::Unavailable => f.write_str("no memory source on this host"),
        }
    }
}

impl std::error::Error for MemoryError {}

/// Where memory figures come from.
pub trait MemorySource: Send + Sync {
    /// The figures now.
    ///
    /// # Errors
    /// [`MemoryError`] naming the file that could not be read, or `Unavailable`.
    fn snapshot(&self) -> Result<MemorySnapshot, MemoryError>;

    /// The processor time of the same cgroup, when it tells one.
    fn cpu(&self) -> Option<CpuCounters> {
        None
    }
}

/// The processor time a cgroup used, and how much it may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuCounters {
    /// `usage_usec` of `cpu.stat`: since the cgroup was made.
    pub usage_usec: u64,
    /// `cpu.max` in thousandths of a core; `None` without a limit.
    pub limit_milli: Option<u64>,
}

/// What a daemon measured of the cgroup it runs in since its process began (#2996, FR-001). On the
/// wire each value is optional: an older daemon, or a host without cgroup files, has none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Measured {
    /// The highest memory in use of any sample, without the page cache that the kernel can take
    /// back: `memory.peak` counts that too, so every build would reach the limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_peak_mib: Option<u64>,
    /// When that was, in Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_peak_at: Option<u64>,
    /// Processes killed for want of memory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oom_kills: Option<u64>,
    /// The processor use over the last sampling interval, in thousandths of a core.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_use_milli: Option<u64>,
    /// The processor limit, in thousandths of a core.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_limit_milli: Option<u64>,
    /// Since when that use is above [`HIGH_PERCENT`] of the limit without a break, in Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_high_since: Option<u64>,
    /// The free space of the daemon's volume.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk_free_mib: Option<u64>,
    /// When the daemon's process began, in Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_started_at: Option<u64>,
    /// How many times a daemon started in this pod, this one included; only in a pod.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pod_starts: Option<u64>,
    /// Whether it keeps its sessions from working until the orchestrator answers; only while it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_held: Option<bool>,
}

/// The use of a limit, in percent, above which it counts as too small (#2996, FR-040).
pub const HIGH_PERCENT: u64 = 90;

/// Whether `used` is above [`HIGH_PERCENT`] of `limit`.
#[must_use]
pub fn is_high(used: u64, limit: u64) -> bool {
    used.saturating_mul(100) > limit.saturating_mul(HIGH_PERCENT)
}

/// Turns the samples of one process into its [`Measured`] values.
#[derive(Debug, Default)]
pub struct Meter {
    measured: Measured,
    /// The last processor time, with the moment it was read: monotonic, and in Unix seconds.
    last_cpu: Option<(CpuCounters, Duration, u64)>,
}

impl Meter {
    /// Take one sample at `at`, any monotonic time, which is `wall` in Unix seconds.
    pub fn record(
        &mut self,
        memory: Option<&MemorySnapshot>,
        cpu: Option<CpuCounters>,
        at: Duration,
        wall: u64,
    ) -> Measured {
        let now = &mut self.measured;
        if let Some(memory) = memory {
            let used = memory.current_mib.saturating_sub(memory.reclaimable_mib);
            if now.memory_peak_mib.is_none_or(|peak| used > peak) {
                (now.memory_peak_mib, now.memory_peak_at) = (Some(used), Some(wall));
            }
            now.oom_kills = Some(memory.events.oom_kill);
        }
        self.record_cpu(cpu, at, wall);
        self.measured
    }

    fn record_cpu(&mut self, cpu: Option<CpuCounters>, at: Duration, wall: u64) {
        let now = &mut self.measured;
        now.cpu_limit_milli = cpu.and_then(|cpu| cpu.limit_milli);
        let last = self.last_cpu;
        if let (Some(cpu), Some((_, before, _))) = (cpu, last) {
            if at <= before {
                self.last_cpu = Some((cpu, at, wall));
                return;
            }
        }
        self.last_cpu = cpu.map(|cpu| (cpu, at, wall));
        // Less than before: the cgroup is another one.
        let used = cpu.zip(last).and_then(|(cpu, (before, since, began))| {
            let used = cpu.usage_usec.checked_sub(before.usage_usec)?;
            let took = u64::try_from((at - since).as_micros()).unwrap_or(u64::MAX);
            Some((used.saturating_mul(1000) / took.max(1), began))
        });
        now.cpu_use_milli = used.map(|(milli, _)| milli);
        let high = used
            .zip(now.cpu_limit_milli)
            .filter(|((milli, _), limit)| is_high(*milli, *limit))
            .map(|((_, began), _)| began);
        now.cpu_high_since = high.map(|began| now.cpu_high_since.unwrap_or(began));
    }
}

/// The cgroup under `root` (`/sys/fs/cgroup` on a host).
#[derive(Debug, Clone)]
pub struct CgroupSource {
    root: PathBuf,
}

impl CgroupSource {
    /// A source reading the cgroup directory `root`.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// This process's own cgroup: `/sys/fs/cgroup`, or, on a cgroup v2 host with no cgroup
    /// namespace, the process's cgroup under it, since the root cgroup has no `memory.current`.
    #[must_use]
    pub fn host() -> Self {
        let base = Path::new("/sys/fs/cgroup");
        let proc = std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
        Self::new(own_cgroup(base, &proc))
    }
}

/// The cgroup v2 directory `proc` (the text of `/proc/self/cgroup`) names under `base`, when it
/// holds `memory.current`; else `base` (a namespaced cgroup reads `0::/`, v1 has no `0::` line).
fn own_cgroup(base: &Path, proc: &str) -> PathBuf {
    let own = proc
        .lines()
        .find_map(|line| line.strip_prefix("0::"))
        .map(|path| path.trim().trim_start_matches('/'))
        .filter(|path| !path.is_empty() && !path.split('/').any(|part| part == ".."))
        .map(|path| base.join(path))
        .filter(|dir| dir.join("memory.current").is_file());
    own.unwrap_or_else(|| base.to_path_buf())
}

impl MemorySource for CgroupSource {
    fn snapshot(&self) -> Result<MemorySnapshot, MemoryError> {
        read(&self.root)
    }

    fn cpu(&self) -> Option<CpuCounters> {
        cpu_of(&self.root)
    }
}

fn cpu_of(root: &Path) -> Option<CpuCounters> {
    let stat = std::fs::read_to_string(root.join("cpu.stat")).ok()?;
    let max = std::fs::read_to_string(root.join("cpu.max")).unwrap_or_default();
    let mut max = max.split_whitespace().map(str::parse::<u64>);
    let limit_milli = match (max.next(), max.next()) {
        (Some(Ok(quota)), Some(Ok(period))) => quota.saturating_mul(1000).checked_div(period),
        _ => None,
    };
    Some(CpuCounters {
        usage_usec: stat_key(&stat, "usage_usec")?,
        limit_milli,
    })
}

/// A source that has nothing: macOS, or a host without cgroup files.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoSource;

impl MemorySource for NoSource {
    fn snapshot(&self) -> Result<MemorySnapshot, MemoryError> {
        Err(MemoryError::Unavailable)
    }
}

/// The sampling interval for a requested number of seconds: `0` and absence mean the default, and
/// the result is at most [`MAX_SAMPLE_SECS`] so an OOM kill shows within 30 seconds (SC-004).
#[must_use]
pub fn sample_interval(requested_secs: Option<u64>) -> Duration {
    let secs = match requested_secs {
        None | Some(0) => DEFAULT_SAMPLE_SECS,
        Some(s) => s.min(MAX_SAMPLE_SECS),
    };
    Duration::from_secs(secs)
}

/// What counters rose between two samples; a counter that went down (a recreated cgroup) is 0.
#[must_use]
pub fn deltas(prev: &MemoryEvents, next: &MemoryEvents) -> MemoryEvents {
    MemoryEvents {
        oom: next.oom.saturating_sub(prev.oom),
        oom_kill: next.oom_kill.saturating_sub(prev.oom_kill),
        max: next.max.saturating_sub(prev.max),
        high: next.high.saturating_sub(prev.high),
    }
}

/// The available memory below which a gate fails: `max(1536, 15% of the limit)`, in MiB.
#[must_use]
pub fn threshold_mib(limit_mib: u64) -> u64 {
    (limit_mib / 100 * 15 + limit_mib % 100 * 15 / 100).max(1536)
}

/// How many units fit: `max(1, floor((limit - reserve) / per_unit))`.
#[must_use]
pub fn cap(limit_mib: u64, reserve_mib: u64, per_unit_mib: u64) -> u64 {
    (limit_mib.saturating_sub(reserve_mib) / per_unit_mib.max(1)).max(1)
}

/// How many build jobs fit: `clamp(floor((limit - reserve) / per_job), 1, nproc)`.
#[must_use]
pub fn jobs(limit_mib: u64, reserve_mib: u64, per_job_mib: u64, nproc: u64) -> u64 {
    (limit_mib.saturating_sub(reserve_mib) / per_job_mib.max(1)).clamp(1, nproc.max(1))
}

/// Reads the cgroup under `root`, with `/proc/meminfo` as the fallback for an unlimited cgroup.
///
/// # Errors
/// [`MemoryError::Unreadable`] naming the file; `Unavailable` when `root` holds no memory file.
pub fn read(root: &Path) -> Result<MemorySnapshot, MemoryError> {
    read_with(root, Path::new("/proc/meminfo"))
}

/// [`read`] with the `meminfo` file named, for tests.
///
/// # Errors
/// As [`read`].
pub fn read_with(root: &Path, meminfo: &Path) -> Result<MemorySnapshot, MemoryError> {
    let limit = limit_mib(root, meminfo)?;
    let current_file = first_existing(&[
        root.join("memory.current"),
        root.join("memory.usage_in_bytes"),
        root.join("memory/memory.usage_in_bytes"),
    ])
    .ok_or(MemoryError::Unavailable)?;
    let current = number(&current_file, false)? / MIB;
    let stat_file = first_existing(&[root.join("memory.stat"), root.join("memory/memory.stat")])
        .ok_or_else(|| unreadable(&root.join("memory.stat")))?;
    let reclaimable = reclaimable_mib(&stat_file)?;
    let available = limit.saturating_add(reclaimable).saturating_sub(current);
    Ok(MemorySnapshot {
        limit_mib: limit,
        current_mib: current,
        reclaimable_mib: reclaimable,
        available_mib: available,
        percent_used: u8::try_from((current.saturating_mul(100) / limit).min(100)).unwrap_or(100),
        events: events(root),
        taken_at: crate::platform::unix_time::unix_secs(),
    })
}

const MIB: u64 = 1024 * 1024;
/// 2^62: a limit at or above it is no limit.
const UNLIMITED: u64 = 1 << 62;

fn unreadable(file: &Path) -> MemoryError {
    MemoryError::Unreadable {
        file: file.display().to_string(),
    }
}

fn first_existing(files: &[PathBuf]) -> Option<PathBuf> {
    files.iter().find(|f| f.exists()).cloned()
}

/// The digits of `text` without leading zeros; `None` when empty or not all digits, or (unless
/// `big`) longer than 18 digits, as the shell library does.
fn digits(text: &str, big: bool) -> Option<&str> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let trimmed = text.trim_start_matches('0');
    let trimmed = if trimmed.is_empty() { "0" } else { trimmed };
    (big || trimmed.len() <= 18).then_some(trimmed)
}

fn compact(file: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    Some(text.chars().filter(|c| !c.is_whitespace()).collect())
}

/// The file's content as a number; an error naming the file when it is anything else.
fn number(file: &Path, big: bool) -> Result<u64, MemoryError> {
    compact(file)
        .as_deref()
        .and_then(|t| digits(t, big))
        .and_then(|d| d.parse().ok())
        .ok_or_else(|| unreadable(file))
}

/// The number after `key` in a `memory.stat` style text, when there is one.
fn stat_key(text: &str, key: &str) -> Option<u64> {
    let line = text
        .lines()
        .find(|l| l.split_whitespace().next() == Some(key))?;
    digits(line.split_whitespace().nth(1)?, false)?.parse().ok()
}

fn reclaimable_mib(stat_file: &Path) -> Result<u64, MemoryError> {
    let text = std::fs::read_to_string(stat_file).map_err(|_| unreadable(stat_file))?;
    let bytes = if let Some(v) =
        stat_key(&text, "inactive_file").or_else(|| stat_key(&text, "total_inactive_file"))
    {
        v
    } else if let (Some(file), Some(active)) =
        (stat_key(&text, "file"), stat_key(&text, "active_file"))
    {
        file.saturating_sub(active)
    } else {
        return Err(unreadable(stat_file));
    };
    Ok(bytes / MIB)
}

/// A limit in bytes as MiB, or `None` for "unlimited".
fn limit_of(file: &Path) -> Result<Option<u64>, MemoryError> {
    let text = compact(file).ok_or_else(|| unreadable(file))?;
    if text == "max" {
        return Ok(None);
    }
    let digits = digits(&text, true).ok_or_else(|| unreadable(file))?;
    // More than 19 digits overflows u64 and is unlimited as well.
    match digits.parse::<u64>() {
        Ok(v) if v < UNLIMITED => Ok(Some(v / MIB)),
        _ => Ok(None),
    }
}

fn limit_mib(root: &Path, meminfo: &Path) -> Result<u64, MemoryError> {
    let mut limit = None;
    let v2 = root.join("memory.max");
    if v2.exists() {
        limit = limit_of(&v2)?;
    }
    if limit.is_none() {
        let v1 = [
            root.join("memory.limit_in_bytes"),
            root.join("memory/memory.limit_in_bytes"),
        ];
        if let Some(file) = first_existing(&v1) {
            limit = limit_of(&file)?;
        }
    }
    let limit = match limit {
        Some(l) => l,
        None => meminfo_total_mib(meminfo)?,
    };
    if limit == 0 {
        return Err(unreadable(&root.join("memory.max")));
    }
    Ok(limit)
}

fn meminfo_total_mib(meminfo: &Path) -> Result<u64, MemoryError> {
    let text = std::fs::read_to_string(meminfo).map_err(|_| unreadable(meminfo))?;
    let kib = text
        .lines()
        .find_map(|l| l.strip_prefix("MemTotal:"))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|d| digits(d, false))
        .and_then(|d| d.parse::<u64>().ok())
        .ok_or_else(|| unreadable(meminfo))?;
    Ok(kib / 1024)
}

/// The counters of `memory.events`; zeros when the file is absent (cgroup v1) or a line is odd:
/// they inform the log, they never gate anything.
fn events(root: &Path) -> MemoryEvents {
    let mut out = MemoryEvents::default();
    let Ok(text) = std::fs::read_to_string(root.join("memory.events")) else {
        return out;
    };
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let (Some(name), Some(value)) = (words.next(), words.next()) else {
            continue;
        };
        let Ok(value) = value.parse::<u64>() else {
            continue;
        };
        match name {
            "oom" => out.oom = value,
            "oom_kill" => out.oom_kill = value,
            "max" => out.max = value,
            "high" => out.high = value,
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn rows() -> Vec<Value> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/memory-budget.json");
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        doc["rows"].as_array().unwrap().clone()
    }

    fn lay_out(row: &Value) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, content) in row["files"].as_object().unwrap() {
            std::fs::write(dir.path().join(name), content.as_str().unwrap()).unwrap();
        }
        dir
    }

    fn read_row(dir: &Path) -> Result<MemorySnapshot, MemoryError> {
        read_with(dir, &dir.join("meminfo"))
    }

    #[test]
    fn every_fixture_row_reads_to_its_expected_figures() {
        for row in rows() {
            let name = row["name"].as_str().unwrap();
            let dir = lay_out(&row);
            let expect = &row["expect"];
            let got = read_row(dir.path());
            if let Some(file) = expect["unreadable"].as_str() {
                let err = got.expect_err(name);
                assert!(
                    matches!(&err, MemoryError::Unreadable { file: f } if f.ends_with(file)),
                    "{name}: {err}"
                );
                continue;
            }
            let snap = got.unwrap_or_else(|e| panic!("{name}: {e}"));
            let want = |key: &str| expect[key].as_u64().unwrap();
            assert_eq!(snap.limit_mib, want("limit"), "{name} limit");
            assert_eq!(snap.available_mib, want("available"), "{name} available");
            assert_eq!(
                u64::from(snap.percent_used),
                want("used_percent"),
                "{name} percent"
            );
            assert_eq!(
                threshold_mib(snap.limit_mib),
                want("threshold"),
                "{name} threshold"
            );
            // The fixture is shared with the shell budget (`scripts/lib/memory.sh`), whose per-unit
            // is 1536 MiB; the daemon's own default (`DEFAULT_PER_UNIT_MIB`) is 4096 MiB (#2964).
            let (reserve, per_unit, per_job) = (DEFAULT_RESERVE_MIB, 1536, DEFAULT_PER_JOB_MIB);
            assert_eq!(
                cap(snap.limit_mib, reserve, per_unit),
                want("cap"),
                "{name} cap"
            );
            let nproc = row["nproc"].as_u64().unwrap();
            assert_eq!(
                jobs(snap.limit_mib, reserve, per_job, nproc),
                want("jobs"),
                "{name} jobs"
            );
            let passes = snap.available_mib >= threshold_mib(snap.limit_mib);
            assert_eq!(passes, expect["gate"] == "PASS", "{name} gate");
        }
    }

    #[test]
    fn the_v1_row_is_read_from_the_v1_files() {
        let row = rows().into_iter().find(|r| r["name"] == "v1-only").unwrap();
        assert!(row["files"].get("memory.max").is_none());
        let snap = read_row(lay_out(&row).path()).unwrap();
        assert_eq!(snap.limit_mib, 4096);
    }

    /// A cgroup v2 host with no cgroup namespace (a CI runner, a bare server): `/sys/fs/cgroup` is
    /// the root cgroup, which has no `memory.current`, so the process's own cgroup is read.
    #[test]
    fn on_a_v2_host_the_process_own_cgroup_is_read_not_the_root() {
        let base = tempfile::tempdir().unwrap();
        std::fs::write(base.path().join("memory.stat"), "inactive_file 0\n").unwrap();
        let own = base.path().join("system.slice/runner.service");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("memory.current"), "1048576\n").unwrap();
        let proc = "0::/system.slice/runner.service\n";
        assert_eq!(own_cgroup(base.path(), proc), own);
    }

    #[test]
    fn a_namespaced_v1_or_unreadable_cgroup_line_keeps_the_base() {
        let base = tempfile::tempdir().unwrap();
        for proc in [
            "0::/\n",
            "4:memory:/docker/abc\n0::/\n",
            "0::/gone.scope\n",
            "0::/../escape\n",
            "",
        ] {
            assert_eq!(own_cgroup(base.path(), proc), base.path(), "{proc:?}");
        }
    }

    #[test]
    fn a_directory_without_memory_files_is_unavailable_not_an_error_to_show() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("meminfo"), "MemTotal: 8388608 kB\n").unwrap();
        assert_eq!(read_row(dir.path()), Err(MemoryError::Unavailable));
        assert_eq!(NoSource.snapshot(), Err(MemoryError::Unavailable));
    }

    #[test]
    fn the_events_file_gives_the_counters_and_a_missing_one_gives_zeros() {
        let row = rows()
            .into_iter()
            .find(|r| r["name"] == "6gib-2gib-used")
            .unwrap();
        let dir = lay_out(&row);
        assert_eq!(
            read_row(dir.path()).unwrap().events,
            MemoryEvents::default()
        );
        std::fs::write(
            dir.path().join("memory.events"),
            "low 0\nhigh 4\nmax 3\noom 2\noom_kill 1\nodd\n",
        )
        .unwrap();
        let events = read_row(dir.path()).unwrap().events;
        assert_eq!(
            events,
            MemoryEvents {
                oom: 2,
                oom_kill: 1,
                max: 3,
                high: 4
            }
        );
    }

    #[test]
    fn deltas_are_what_rose_and_a_reset_counter_gives_zero() {
        let prev = MemoryEvents {
            oom: 1,
            oom_kill: 5,
            max: 2,
            high: 0,
        };
        let next = MemoryEvents {
            oom: 3,
            oom_kill: 6,
            max: 2,
            high: 0,
        };
        assert_eq!(
            deltas(&prev, &next),
            MemoryEvents {
                oom: 2,
                oom_kill: 1,
                max: 0,
                high: 0
            }
        );
        assert_eq!(deltas(&next, &prev), MemoryEvents::default());
    }

    #[test]
    fn the_sample_interval_is_never_longer_than_thirty_seconds() {
        assert_eq!(sample_interval(None), Duration::from_secs(15));
        assert_eq!(sample_interval(Some(0)), Duration::from_secs(15));
        assert_eq!(sample_interval(Some(5)), Duration::from_secs(5));
        assert_eq!(sample_interval(Some(30)), Duration::from_secs(30));
        assert_eq!(sample_interval(Some(3600)), Duration::from_secs(30));
        assert_eq!(sample_interval(Some(u64::MAX)), Duration::from_secs(30));
    }

    #[test]
    fn percent_used_is_rounded_down_and_capped_at_100() {
        let row = rows()
            .into_iter()
            .find(|r| r["name"] == "6gib-2gib-used")
            .unwrap();
        let dir = lay_out(&row);
        std::fs::write(dir.path().join("memory.current"), "9663676416\n").unwrap();
        assert_eq!(read_row(dir.path()).unwrap().percent_used, 100);
        assert_eq!(read_row(dir.path()).unwrap().available_mib, 0);
    }

    #[test]
    fn the_processor_time_and_its_limit_are_read_from_the_cgroup() {
        let dir = tempfile::tempdir().unwrap();
        let source = CgroupSource::new(dir.path());
        assert_eq!(source.cpu(), None);
        let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
        write(
            "cpu.stat",
            "usage_usec 1500000\nuser_usec 1\nsystem_usec 2\n",
        );
        let of = |limit_milli| {
            Some(CpuCounters {
                usage_usec: 1_500_000,
                limit_milli,
            })
        };
        assert_eq!(source.cpu(), of(None), "the root cgroup has no limit file");
        for (text, limit) in [
            ("max 100000\n", None),
            ("250000 100000\n", Some(2500)),
            ("50000 100000\n", Some(500)),
            ("50000 0\n", None),
            ("odd\n", None),
        ] {
            write("cpu.max", text);
            assert_eq!(source.cpu(), of(limit), "{text}");
        }
        write("cpu.stat", "nr_periods 0\n");
        assert_eq!(source.cpu(), None);
    }

    fn used(current_mib: u64, reclaimable_mib: u64, oom_kill: u64) -> MemorySnapshot {
        MemorySnapshot {
            limit_mib: 4096,
            current_mib,
            reclaimable_mib,
            available_mib: 4096 + reclaimable_mib - current_mib,
            percent_used: 0,
            events: MemoryEvents {
                oom_kill,
                ..MemoryEvents::default()
            },
            taken_at: 0,
        }
    }

    /// #2996 FR-001: a build that fills the page cache does not reach the limit.
    #[test]
    fn the_peak_is_the_highest_use_without_the_page_cache() {
        let mut meter = Meter::default();
        let mut sample = |memory: Option<MemorySnapshot>, wall| {
            let got = meter.record(memory.as_ref(), None, Duration::from_secs(wall), wall);
            (got.memory_peak_mib, got.memory_peak_at, got.oom_kills)
        };
        assert_eq!(sample(None, 1), (None, None, None));
        assert_eq!(
            sample(Some(used(4000, 3000, 0)), 2),
            (Some(1000), Some(2), Some(0))
        );
        assert_eq!(
            sample(Some(used(3000, 500, 0)), 3),
            (Some(2500), Some(3), Some(0))
        );
        assert_eq!(
            sample(Some(used(4096, 1700, 1)), 4),
            (Some(2500), Some(3), Some(1))
        );
        assert_eq!(sample(None, 5), (Some(2500), Some(3), Some(1)), "kept");
    }

    #[test]
    fn the_processor_use_is_that_of_the_last_interval_and_says_since_when_it_is_high() {
        let mut meter = Meter::default();
        let mut sample = |usage_msec: u64, limit_milli, secs: u64| {
            let cpu = CpuCounters {
                usage_usec: usage_msec * 1000,
                limit_milli,
            };
            let got = meter.record(None, Some(cpu), Duration::from_secs(secs), 1000 + secs);
            (got.cpu_use_milli, got.cpu_limit_milli, got.cpu_high_since)
        };
        let two = Some(2000);
        assert_eq!(
            sample(9_000, two, 0),
            (None, two, None),
            "one sample is no use"
        );
        assert_eq!(sample(24_000, two, 10), (Some(1500), two, None));
        assert_eq!(
            sample(42_000, two, 20),
            (Some(1800), two, None),
            "90% is not above it"
        );
        assert_eq!(sample(61_000, two, 30), (Some(1900), two, Some(1020)));
        assert_eq!(
            sample(80_000, two, 40),
            (Some(1900), two, Some(1020)),
            "the start is kept"
        );
        assert_eq!(
            sample(80_000, two, 40),
            (Some(1900), two, Some(1020)),
            "no time went by"
        );
        assert_eq!(sample(81_000, two, 50), (Some(100), two, None));
        assert_eq!(
            sample(100_000, two, 60),
            (Some(1900), two, Some(1050)),
            "it begins again"
        );
        assert_eq!(
            sample(119_000, None, 70),
            (Some(1900), None, None),
            "no limit, no share"
        );
        assert_eq!(sample(5, two, 80), (None, two, None), "another cgroup");
    }
}
