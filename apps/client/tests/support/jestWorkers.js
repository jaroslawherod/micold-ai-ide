// How many workers a Jest run takes (#3545). Jest alone takes one less than the CPUs Node reports, which on
// 2 CPUs is a run in the main process: that one never exits, as a handle a test left open keeps it alive
// (workers are ended by Jest). And an older Node reports the host's cores, not the container's limit.
const fs = require("fs");
const os = require("os");

/** The CPUs that cgroup v2's `cpu.max` ("<quota> <period>" or "max <period>") allows; none without a limit. */
function cpuLimit(cpuMax) {
  const [quota, period] = String(cpuMax).trim().split(/\s+/).map(Number);
  return quota > 0 && period > 0 ? quota / period : undefined;
}

/** `maxWorkers` for `parallelism` CPUs under `limit`; undefined leaves Jest's default. Never fewer than 2. */
function workersFor(parallelism, limit) {
  if (limit === undefined && parallelism > 2) return undefined;
  return Math.max(2, Math.floor(Math.min(parallelism, limit ?? parallelism)));
}

function maxWorkers(file = "/sys/fs/cgroup/cpu.max") {
  let cpuMax = "";
  try {
    cpuMax = fs.readFileSync(file, "utf8");
  } catch {
    // Not Linux, or no cgroup v2.
  }
  return workersFor(os.availableParallelism(), cpuLimit(cpuMax));
}

module.exports = { cpuLimit, maxWorkers, workersFor };
