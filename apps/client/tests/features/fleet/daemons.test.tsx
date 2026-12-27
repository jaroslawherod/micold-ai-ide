// #2061 M5g3a: the daemons in Settings › Daemons: details from the registry, reconnect, and forget
// for a daemon that is not linked (refused while it is online).
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react-native";
import { createMockApi, MOCK_PROTOCOL_VERSION } from "@micold/protocol/mock";
import { daemonId } from "@micold/protocol";
import { localeStore } from "../../../src/i18n/localeStore";
import { openSettings } from "../../support/settings";

jest.setTimeout(20_000);
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));

const row = (id: string) => screen.getByTestId(`daemon-row-${id}`);

describe("daemon connections (#2061 M5g3a)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("lists each daemon with its status, kind and protocol version", async () => {
    await openSettings();
    expect(within(row("d1")).getByText("workstation")).toBeTruthy();
    expect(screen.getByTestId("daemon-status-d1")).toHaveTextContent("Online");
    expect(within(row("d1")).getByText(`kubernetes · protocol ${MOCK_PROTOCOL_VERSION}`, { exact: false })).toBeTruthy();
    expect(within(row("d2")).getByText("build-box")).toBeTruthy();
  });

  it("keeps forget for a daemon that is not linked", async () => {
    const mock = await openSettings();
    expect(within(row("d1")).getByRole("button", { name: "Forget" })).toBeDisabled();
    await act(async () => mock.control.pushChange({ kind: "daemon-status", daemonId: daemonId("d1"), status: "offline" }));
    expect(screen.getByTestId("daemon-status-d1")).toHaveTextContent("Offline");
    expect(within(row("d1")).getByRole("button", { name: "Forget" })).toBeEnabled();
    expect(within(row("d1")).getByRole("button", { name: "Reconnect" })).toBeDisabled();
  });

  it("asks first, then forgets the daemon and its rows leave the list", async () => {
    const mock = await openSettings();
    await act(async () => mock.control.pushChange({ kind: "daemon-status", daemonId: daemonId("d2"), status: "offline" }));
    await press(within(row("d2")).getByRole("button", { name: "Forget" }));
    expect(screen.getByText(/Forget build-box\?/)).toBeTruthy();
    await press(within(row("d2")).getByRole("button", { name: "Forget daemon" }));
    await waitFor(() => expect(screen.queryByTestId("daemon-row-d2")).toBeNull());
    const snap = await mock.api.orchestrator.getSnapshot();
    expect(snap.daemons.map((d) => d.id)).toEqual(["d1"]);
    expect(snap.projects.every((p) => p.daemonId === "d1")).toBe(true);
  });

  it("does not forget when cancelled, and an online daemon is refused by the orchestrator", async () => {
    const mock = await openSettings();
    await expect(mock.api.orchestrator.forgetDaemon(daemonId("d1"))).rejects.toMatchObject({ code: "refused", reason: "daemon_online" });
    await act(async () => mock.control.pushChange({ kind: "daemon-status", daemonId: daemonId("d2"), status: "offline" }));
    await press(within(row("d2")).getByRole("button", { name: "Forget" }));
    await press(within(row("d2")).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByTestId("daemon-forget-confirm-d2")).toBeNull();
    expect(row("d2")).toBeTruthy();
  });

  it("reconnect takes the daemon offline and it comes back online", async () => {
    await openSettings();
    // The mock daemon is offline only briefly: on a loaded runner real time can pass the whole window
    // before the first look, so the clock is faked and moves only when told.
    jest.useFakeTimers();
    try {
      await press(within(row("d1")).getByRole("button", { name: "Reconnect" }));
      expect(screen.getByTestId("daemon-status-d1")).toHaveTextContent("Offline");
      await act(async () => jest.advanceTimersByTime(1000));
      expect(screen.getByTestId("daemon-status-d1")).toHaveTextContent("Online");
    } finally {
      jest.useRealTimers();
    }
  });

  it("shows the daemons in Polish", async () => {
    localeStore.getState().setLocale("pl");
    await openSettings();
    expect(screen.getByText("Demony")).toBeTruthy();
    expect(within(row("d1")).getByRole("button", { name: "Połącz ponownie" })).toBeTruthy();
  });
});

describe("upgrade notice of the explicit session environment (#2175, FR-046)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("lists the dropped names, names only, on the daemon that reported them", async () => {
    const mock = createMockApi();
    mock.control.setEnvNotice(daemonId("d1"), ["AWS_SECRET_ACCESS_KEY", "SSH_AUTH_SOCK"]);
    await openSettings(mock);
    expect(screen.getByTestId("daemon-env-notice-d1")).toHaveTextContent(/: AWS_SECRET_ACCESS_KEY, SSH_AUTH_SOCK\./);
    expect(screen.queryByTestId("daemon-env-notice-d2")).toBeNull();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    const mock = createMockApi();
    mock.control.setEnvNotice(daemonId("d1"), ["TOKEN_X"]);
    await openSettings(mock);
    expect(screen.getByTestId("daemon-env-notice-d1")).toHaveTextContent(/^Sesje nie dziedziczą już tych zmiennych/);
  });

  it("dismisses the notice: the orchestrator forgets it and the row stops showing it", async () => {
    const mock = createMockApi();
    mock.control.setEnvNotice(daemonId("d1"), ["TOKEN_X"]);
    await openSettings(mock);
    const dismiss = jest.spyOn(mock.api.orchestrator, "dismissEnvNotice");
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Dismiss the notice of workstation" })));
    expect(dismiss).toHaveBeenCalledWith(daemonId("d1"));
    expect(screen.queryByTestId("daemon-env-notice-d1")).toBeNull();
    // Gone for good: a fresh read of the details carries no notice.
    const details = await mock.api.orchestrator.listDaemonDetails();
    expect(details.find((d) => d.id === daemonId("d1"))?.envNotice).toBeUndefined();
  });

  it("renders the notice a local-mode daemon sent with the orchestrator's local sign-in (no orchestrator service of its own)", async () => {
    // Local mode is the orchestrator in the daemon's process, signed in as "Local": its details carry the same `envNotice`.
    const mock = createMockApi();
    mock.control.setEnvNotice(daemonId("d1"), ["AWS_SECRET_ACCESS_KEY"]);
    await openSettings(mock);
    expect(screen.getByTestId("daemon-env-notice-d1")).toHaveTextContent(/AWS_SECRET_ACCESS_KEY/);
  });
});
