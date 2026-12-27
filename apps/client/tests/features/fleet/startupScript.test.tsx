// #2061 T224 (M6a3): a daemon's start script in the settings dialog: the daemon's own policy line,
// how the last run went, the output of a run that went wrong, a restart note, a refresh, Polish.
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { daemonId } from "@micold/protocol";
import { localeStore } from "../../../src/i18n/localeStore";
import { openSettings } from "../../support/settings";

jest.setTimeout(20_000);
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));


const d1 = daemonId("d1");
const policy = "script /srv/start.sh, shell /bin/sh, timeout 300 s, on_failure Warn, run OncePerContainer, export_env true";

describe("start script (#2061 M6a3)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("says a daemon without a start script has none", async () => {
    await openSettings();
    expect(screen.getByTestId("settings-startup-d1")).toBeTruthy();
    expect(screen.getAllByText("This daemon has no start script.").length).toBeGreaterThan(0);
    expect(screen.queryByTestId("startup-policy-d1")).toBeNull();
  });

  it("shows the policy line and that it has not run", async () => {
    const mock = createMockApi();
    mock.control.setStartup(d1, { configured: true, policy, restartNeeded: false });
    await openSettings(mock);
    expect(screen.getByTestId("startup-policy-d1").props.children).toBe(policy);
    expect(screen.getByText("It has not run in this start.")).toBeTruthy();
  });

  it("shows a run that went wrong with its reason and its output", async () => {
    const mock = createMockApi();
    mock.control.setStartup(d1, { configured: true, policy, restartNeeded: false, last: { outcome: "warned", reason: { kind: "exit", detail: "3" }, finishedAt: 1_700_000_000, output: ["npm ERR! 404", "done"] } });
    await openSettings(mock);
    expect(screen.getByTestId("startup-last-d1").props.children).toContain("failed, the daemon serves (exit status 3)");
    expect(screen.getByTestId("startup-output-d1").props.children).toBe("npm ERR! 404\ndone");
  });

  it("shows a run that went well without output", async () => {
    const mock = createMockApi();
    mock.control.setStartup(d1, { configured: true, policy, restartNeeded: false, last: { outcome: "ok", finishedAt: 1_700_000_000, output: [] } });
    await openSettings(mock);
    expect(screen.getByTestId("startup-last-d1").props.children).toContain("Last run: ran,");
    expect(screen.queryByTestId("startup-output-d1")).toBeNull();
  });

  it("names a timeout and a missing file", async () => {
    const mock = createMockApi();
    mock.control.setStartup(d1, { configured: true, restartNeeded: false, last: { outcome: "failed", reason: { kind: "timeout" }, finishedAt: 1, output: [] } });
    await openSettings(mock);
    expect(screen.getByTestId("startup-last-d1").props.children).toContain("failed, the daemon refused to start (timed out)");
    mock.control.setStartup(d1, { configured: true, restartNeeded: false, last: { outcome: "failed", reason: { kind: "file_missing", detail: "/etc/start.sh" }, finishedAt: 1, output: [] } });
    await press(screen.getAllByLabelText("Refresh start script")[0]!);
    expect(screen.getByTestId("startup-last-d1").props.children).toContain("file unreadable: /etc/start.sh");
    mock.control.setStartup(d1, { configured: true, restartNeeded: false, last: { outcome: "failed", reason: { kind: "spawn", detail: "no such shell" }, finishedAt: 1, output: [] } });
    await press(screen.getAllByLabelText("Refresh start script")[0]!);
    expect(screen.getByTestId("startup-last-d1").props.children).toContain("could not start: no such shell");
  });

  it("tells that a restart applies a changed configuration, and refreshes", async () => {
    const mock = createMockApi();
    await openSettings(mock);
    expect(screen.queryByTestId("startup-restart-d1")).toBeNull();
    mock.control.setStartup(d1, { configured: true, policy, restartNeeded: true });
    await press(screen.getAllByLabelText("Refresh start script")[0]!);
    expect(screen.getByTestId("startup-restart-d1")).toBeTruthy();
    expect(screen.getByTestId("startup-policy-d1")).toBeTruthy();
  });

  it("is in Polish", async () => {
    localeStore.getState().setLocale("pl");
    const mock = createMockApi();
    mock.control.setStartup(d1, { configured: true, policy, restartNeeded: false, last: { outcome: "failed", reason: { kind: "signal", detail: "9" }, finishedAt: 1_700_000_000, output: [] } });
    await openSettings(mock);
    expect(screen.getAllByText("Skrypt startowy").length).toBeGreaterThan(0);
    expect(screen.getByTestId("startup-last-d1").props.children).toContain("nie powiódł się, demon odmówił startu (sygnał 9)");
  });
});

describe("editing the start script (#2061 M6a3b)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  const group = () => within(screen.getByTestId("settings-startup-d1"));

  it("offers no Edit until the daemon has said whether the script is editable (#2198)", async () => {
    const mock = createMockApi();
    const say = new Map<string, () => void>();
    const real = mock.api.orchestrator.getStartupScript.bind(mock.api.orchestrator);
    mock.api.orchestrator.getStartupScript = (d) => new Promise<void>((resolve) => say.set(d, resolve)).then(() => real(d));
    await openSettings(mock);
    expect(group().queryByLabelText("Edit start script")).toBeNull();
    await act(async () => say.get("d1")!());
    await waitFor(() => expect(group().getByLabelText("Edit start script")).toBeTruthy());
  });

  it("still offers Edit when the editability read failed, and Refresh reads it again (#2198)", async () => {
    const mock = createMockApi();
    mock.control.setStartupEditable(d1, false);
    const orch = mock.api.orchestrator;
    const real = orch.getStartupScript.bind(orch);
    let reads = 0;
    orch.getStartupScript = (d) => (reads++ === 0 ? Promise.reject(new Error("offline")) : real(d));
    await openSettings(mock);
    // The failed read says nothing: Edit stays offered, and pressing it reads again and learns the truth.
    await waitFor(() => expect(group().getByLabelText("Edit start script")).toBeTruthy());
    await press(group().getByLabelText("Edit start script"));
    await waitFor(() => expect(group().getByTestId("startup-read-only-d1")).toBeTruthy());
    expect(group().queryByLabelText("Edit start script")).toBeNull();
  });

  it("writes an inline script, then says it runs at the next start", async () => {
    const mock = await openSettings();
    await press(group().getByLabelText("Edit start script"));
    expect(group().getByTestId("startup-form-d1")).toBeTruthy();
    const save = group().getByLabelText("Save start script");
    expect(save.props.accessibilityState?.disabled).toBe(true);
    await act(async () => fireEvent.changeText(group().getByLabelText("Script text"), "npm ci\n"));
    await act(async () => fireEvent.changeText(group().getByLabelText("Timeout in seconds (empty: the default, 300)"), "120"));
    await press(group().getByTestId("startup-on-failure-warn"));
    await press(group().getByLabelText("Save start script"));
    expect(group().queryByTestId("startup-form-d1")).toBeNull();
    expect(group().getByTestId("startup-restart-d1")).toBeTruthy();
    expect(await mock.api.orchestrator.getStartupScript(d1)).toEqual({
      editable: true,
      script: { source: { kind: "inline", text: "npm ci\n" }, timeoutSecs: 120, onFailure: "warn", run: "every_start", exportEnv: true },
    });
  });

  it("opens with the script it has, removes it, and keeps a bad timeout from being sent", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.setStartupScript(d1, { source: { kind: "file", path: "/srv/start.sh" }, onFailure: "refuse", run: "once_per_container", exportEnv: false });
    await openSettings(mock);
    await press(group().getByLabelText("Edit start script"));
    expect(group().getByLabelText("Script path on the daemon's machine (absolute)").props.value).toBe("/srv/start.sh");
    await act(async () => fireEvent.changeText(group().getByLabelText("Timeout in seconds (empty: the default, 300)"), "9999"));
    expect(group().getByText("Enter whole seconds from 1 to 3600, or leave it empty.")).toBeTruthy();
    expect(group().getByLabelText("Save start script").props.accessibilityState?.disabled).toBe(true);
    await press(group().getByLabelText("Remove start script"));
    expect(group().queryByTestId("startup-form-d1")).toBeNull();
    expect(await mock.api.orchestrator.getStartupScript(d1)).toEqual({ editable: true });
  });

  it("shows the daemon's refusal and keeps the form open", async () => {
    const mock = createMockApi();
    await openSettings(mock);
    await press(group().getByLabelText("Edit start script"));
    await press(group().getByTestId("startup-source-file"));
    await act(async () => fireEvent.changeText(group().getByLabelText("Script path on the daemon's machine (absolute)"), "relative.sh"));
    await press(group().getByLabelText("Save start script"));
    expect(group().getByTestId("startup-form-d1")).toBeTruthy();
    expect(group().getByRole("alert").props.children).toContain("The start script is not valid");
  });

  it("says a daemon that may not change it is read only, in Polish too", async () => {
    const mock = createMockApi();
    mock.control.setStartupEditable(d1, false);
    localeStore.getState().setLocale("pl");
    await openSettings(mock);
    // The daemon's answer is read with the group, not on Edit: the note shows and Edit never does (#2198).
    expect(group().getByTestId("startup-read-only-d1")).toBeTruthy();
    expect(group().queryByTestId("startup-form-d1")).toBeNull();
    expect(group().queryByLabelText("Edytuj skrypt startowy")).toBeNull();
  });
});
