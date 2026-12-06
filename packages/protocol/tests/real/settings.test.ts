// #2061 T101: daemon settings, Jira token and label mapping on the real client, over a fake socket (contracts/settings-ws.md).
import { ApiError } from "../../src/api";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { daemonId, projectId } from "../../src/types";
import { FakeClock, FakeTransport } from "../fakes";

async function connected() {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
  await snap;
  return { transport, api, lastId: () => transport.sent.at(-1)!.id as number };
}

const d1 = daemonId("d1");
const p1 = projectId("d1:p1");
const wire = { pull_requests: false, github_issues: true, jira: false, worktree_guard: true, notifications: true, save_terminal_history: false, default_provider: "claude_code", env_include_enabled: true, env_include_script_path: "/home/u/.bashrc", env_include_timeout_secs: 10, default_prompt_template: "" };

describe("RealOrchestratorApi settings (#2061 M5d)", () => {
  it("reads the settings, and sends only the switches that changed", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.getSettings(d1);
    expect(transport.sent.at(-1)).toMatchObject({ type: "get_settings", daemon: "d1" });
    transport.deliver({ id: lastId(), type: "settings", settings: wire });
    expect(await read).toEqual({ pullRequests: false, githubIssues: true, jira: false, worktreeGuard: true, notifications: true, saveTerminalHistory: false, defaultProvider: "claude_code", envIncludeEnabled: true, envIncludeScriptPath: "/home/u/.bashrc", envIncludeTimeoutSecs: 10, defaultPromptTemplate: "" });
    const changed = api.updateSettings(d1, { pullRequests: true, saveTerminalHistory: false });
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "update_settings", daemon: "d1", pull_requests: true, save_terminal_history: false });
    transport.deliver({ id: lastId(), type: "settings", settings: { ...wire, pull_requests: true } });
    expect((await changed).pullRequests).toBe(true);
  });

  it("sends the default prompt template as written and reads it back", async () => {
    const { api, transport, lastId } = await connected();
    const saved = api.updateSettings(d1, { defaultPromptTemplate: "Fix {issue}\n" });
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "update_settings", daemon: "d1", default_prompt_template: "Fix {issue}\n" });
    transport.deliver({ id: lastId(), type: "settings", settings: { ...wire, default_prompt_template: "Fix {issue}\n" } });
    expect((await saved).defaultPromptTemplate).toBe("Fix {issue}\n");
  });

  it("sends the environment-include fields, and reads what the daemon kept", async () => {
    const { api, transport, lastId } = await connected();
    const changed = api.updateSettings(d1, { envIncludeEnabled: false, envIncludeScriptPath: "/home/u/.profile", envIncludeTimeoutSecs: 30 });
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "update_settings", daemon: "d1", env_include_enabled: false, env_include_script_path: "/home/u/.profile", env_include_timeout_secs: 30 });
    transport.deliver({ id: lastId(), type: "settings", settings: { ...wire, env_include_enabled: false, env_include_script_path: "/home/u/.profile", env_include_timeout_secs: 20 } });
    expect(await changed).toMatchObject({ envIncludeEnabled: false, envIncludeScriptPath: "/home/u/.profile", envIncludeTimeoutSecs: 20 });
  });

  it("reads and writes the start script as it is edited (#2061 M6a3b)", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.getStartupScript(d1);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "get_startup_script", daemon: "d1" });
    transport.deliver({ id: lastId(), type: "startup_script", editable: true, script: { source: { file: "/srv/s.sh" }, shell: null, timeout_secs: null, on_failure: "warn", run: "every_start", export_env: true } });
    expect(await read).toEqual({ editable: true, script: { source: { kind: "file", path: "/srv/s.sh" }, onFailure: "warn", run: "every_start", exportEnv: true } });

    const inline = { source: { kind: "inline" as const, text: "echo hi" }, shell: "/bin/bash", timeoutSecs: 60, onFailure: "refuse" as const, run: "once_per_container" as const, exportEnv: false };
    const saved = api.setStartupScript(d1, inline);
    const wire = { source: { inline: "echo hi" }, shell: "/bin/bash", timeout_secs: 60, on_failure: "refuse", run: "once_per_container", export_env: false };
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "set_startup_script", daemon: "d1", script: wire });
    transport.deliver({ id: lastId(), type: "startup_script", editable: true, script: wire });
    expect(await saved).toEqual({ editable: true, script: inline });

    const removed = api.setStartupScript(d1, null);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "set_startup_script", daemon: "d1", script: null });
    transport.deliver({ id: lastId(), type: "startup_script", editable: false, script: null });
    expect(await removed).toEqual({ editable: false });
  });

  it("reads the start script: the policy, the last run and its output (#2061 M6a3)", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.getStartup(d1);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "get_startup", daemon: "d1" });
    transport.deliver({ id: lastId(), type: "startup", startup: { configured: true, policy: "script /s.sh", restart_needed: true, last: { outcome: "warned", reason: { kind: "exit", detail: "3" }, finished_at: 1_700_000_000, output: ["boom"] } } });
    expect(await read).toEqual({ configured: true, policy: "script /s.sh", restartNeeded: true, last: { outcome: "warned", reason: { kind: "exit", detail: "3" }, finishedAt: 1_700_000_000, output: ["boom"] } });
    const bare = api.getStartup(d1);
    transport.deliver({ id: lastId(), type: "startup", startup: { configured: false, restart_needed: false } });
    expect(await bare).toEqual({ configured: false, restartNeeded: false });
    const ok = api.getStartup(d1);
    transport.deliver({ id: lastId(), type: "startup", startup: { configured: true, restart_needed: false, last: { outcome: "ok", finished_at: 5 } } });
    expect(await ok).toEqual({ configured: true, restartNeeded: false, last: { outcome: "ok", finishedAt: 5, output: [] } });
  });

  it("passes the daemon's refusal to save through as io_failed", async () => {
    const { api, transport, lastId } = await connected();
    const saved = api.updateSettings(d1, { jira: true });
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "io_failed", message: "x" });
    await expect(saved).rejects.toEqual(new ApiError("refused", "io_failed"));
  });

  it("saves and removes a Jira token and reads only whether one is stored", async () => {
    const { api, transport, lastId } = await connected();
    const set = api.setJiraToken(d1, p1, "ATATT3x");
    expect(transport.sent.at(-1)).toMatchObject({ type: "set_jira_token", daemon: "d1", project: "d1:p1", token: "ATATT3x" });
    transport.deliver({ id: lastId(), type: "jira_token", saved: true });
    expect(await set).toBe(true);
    const removed = api.setJiraToken(d1, p1, null);
    expect(transport.sent.at(-1)).toMatchObject({ type: "set_jira_token", token: null });
    transport.deliver({ id: lastId(), type: "jira_token", saved: false });
    expect(await removed).toBe(false);
    const state = api.getJiraToken(d1, p1);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "get_jira_token", daemon: "d1", project: "d1:p1" });
    transport.deliver({ id: lastId(), type: "jira_token", saved: true });
    expect(await state).toBe(true);
  });

  it("reads the GitHub tokens state, switches the opt-in and saves or removes the token", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.getGithubTokens(d1);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "get_github_tokens", daemon: "d1" });
    transport.deliver({ id: lastId(), type: "github_tokens", enabled: false, saved: false });
    expect(await read).toEqual({ enabled: false, saved: false });
    const on = api.setGithubTokensEnabled(d1, true);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "set_github_tokens", daemon: "d1", enabled: true });
    transport.deliver({ id: lastId(), type: "github_tokens", enabled: true, saved: false });
    expect(await on).toEqual({ enabled: true, saved: false });
    const set = api.setGithubToken(d1, "github_pat_x");
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "set_github_token", daemon: "d1", token: "github_pat_x" });
    transport.deliver({ id: lastId(), type: "github_tokens", enabled: true, saved: true });
    expect(await set).toEqual({ enabled: true, saved: true });
    const removed = api.setGithubToken(d1, null);
    expect(transport.sent.at(-1)).toMatchObject({ type: "set_github_token", token: null });
    transport.deliver({ id: lastId(), type: "github_tokens", enabled: true, saved: false });
    expect(await removed).toEqual({ enabled: true, saved: false });
    const refused = api.setGithubToken(d1, " ");
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "invalid_token", message: "x" });
    await expect(refused).rejects.toEqual(new ApiError("refused", "invalid_token"));
  });

  it("reads a daemon's held tokens, never a value, and passes on an older daemon's refusal (#2126 M6)", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.getHeldTokens(d1);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "get_held_tokens", daemon: "d1" });
    transport.deliver({ id: lastId(), type: "held_tokens", tokens: [{ name: "org", project: "github.com/o/r", task: "location:d1:p#" }] });
    expect(await read).toEqual([{ name: "org", project: "github.com/o/r", task: "location:d1:p#" }]);
    const old = api.getHeldTokens(d1);
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "unsupported", message: "x" });
    await expect(old).rejects.toEqual(new ApiError("refused", "unsupported"));
  });

  it("reads and replaces the label mapping", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.getLabelMapping(d1);
    expect(transport.sent.at(-1)).toMatchObject({ type: "get_label_mapping", daemon: "d1" });
    transport.deliver({ id: lastId(), type: "label_mapping", entries: [{ label: "bug", type: "fix" }] });
    expect(await read).toEqual([{ label: "bug", type: "fix" }]);
    const set = api.setLabelMapping(d1, [{ label: "chore", type: "chore" }]);
    expect(transport.sent.at(-1)).toMatchObject({ type: "set_label_mapping", entries: [{ label: "chore", type: "chore" }] });
    transport.deliver({ id: lastId(), type: "label_mapping", entries: [{ label: "chore", type: "chore" }] });
    expect(await set).toEqual([{ label: "chore", type: "chore" }]);
  });
});
