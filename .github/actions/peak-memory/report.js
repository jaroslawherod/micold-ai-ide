// The post step of the peak-memory action: annotate the job with its peak memory. Never fails the job.
const { execFileSync } = require("child_process");
const path = require("path");
const script = path.join(__dirname, "..", "..", "..", "scripts", "ci", "ci-peak-memory.sh");
try {
  execFileSync("bash", [script, "report"], { stdio: "inherit" });
} catch (e) {
  console.log(`peak memory: not reported (${e.message})`);
}
