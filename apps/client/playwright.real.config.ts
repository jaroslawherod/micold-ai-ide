// #2996 T073, #3060 T047, #3061: the real web export in Chromium against a real orchestrator and daemon. Not run by itself: a
// Rust test that plays the installation (`worker_tuning_e2e.rs`, `flow_refusal_e2e.rs`, `auto_fix_e2e.rs`, `token_use_e2e.rs`,
// `flow_steps_e2e.rs`, `flow_named_e2e.rs`, `project_flow_e2e.rs`, `send_now_e2e.rs`) starts it with
// its own spec and says where the orchestrator is.
import { defineConfig, devices } from "@playwright/test";

/** The one origin that the harness's listener allows (`ws_support.rs`, `ALLOWED`). */
const PORT = 8731;
const channel = process.env.PW_CHROMIUM_CHANNEL;

export default defineConfig({
  testDir: "e2e",
  testMatch: /(worker-tuning|flow-refusal|coordinator-auto-fix|token-use|task-steps|named-flow|project-flow|send-now)\.spec\.ts/,
  grep: /real orchestrator/,
  reporter: "list",
  use: { baseURL: `http://127.0.0.1:${PORT}`, trace: "off" },
  webServer: { command: `node e2e/serve.mjs dist-e2e ${PORT}`, url: `http://127.0.0.1:${PORT}/`, reuseExistingServer: false },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"], ...(channel ? { channel } : {}) } }],
});
