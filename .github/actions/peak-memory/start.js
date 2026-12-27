// Starts the sampler of scripts/ci/ci-peak-memory.sh; report.js, the post step, reports the peak.
// Never fails the job.
const { execFileSync } = require("child_process");
const path = require("path");
const script = path.join(__dirname, "..", "..", "..", "scripts", "ci", "ci-peak-memory.sh");
try {
  execFileSync("bash", [script, "start"], { stdio: "inherit" });
} catch (e) {
  console.log(`peak memory: not started (${e.message})`);
}
