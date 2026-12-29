// The content view: a structured session's live transcript (#2061 T053), a terminal session's
// terminal, and the unreachable marker.
import React from "react";
import { AccessibilityInfo, Animated } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import type { BindingNotice } from "@micold/protocol";
import { SessionContent } from "../../../src/features/sessions/SessionContent";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";
import { WithBar } from "../../support/bar";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);

describe("SessionContent", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));
  const first = async (api: ReturnType<typeof createMockApi>) => (await api.api.orchestrator.getSnapshot()).sessions[0]!.id;

  it("shows a structured session's live transcript and composer (#2061 T053)", async () => {
    const mock = createMockApi();
    const id = await first(mock);
    const read = jest.fn(async () => []);
    mock.api.orchestrator.readSession = read;
    const { view } = renderWithApi(
      <SnapshotProvider>
        <WithBar>
          <SessionContent sessionId={id} />
        </WithBar>
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    expect(screen.getByTestId("transcript-view")).toBeTruthy();
    expect(screen.getByText(`Hello from ${id}`)).toBeTruthy();
    expect(screen.getByLabelText("Prompt")).toBeTruthy();
    expect(read).not.toHaveBeenCalled();
  });

  it("says the daemon is offline instead of opening its transcript, and opens it once it is back", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    const s = snap.sessions.find((x) => x.kind === "structured")!;
    const daemon = snap.projects.find((p) => p.id === snap.locations.find((l) => l.id === s.locationId)!.projectId)!.daemonId;
    const { view } = renderWithApi(
      <SnapshotProvider>
        <WithBar>
          <SessionContent sessionId={s.id} />
        </WithBar>
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    await act(async () => mock.control.pushChange({ kind: "daemon-status", daemonId: daemon, status: "offline" }));
    expect(screen.getByText("The daemon is offline. The transcript returns when it is back.")).toBeTruthy();
    expect(screen.queryByTestId("transcript-view")).toBeNull();
    await act(async () => mock.control.pushChange({ kind: "daemon-status", daemonId: daemon, status: "online" }));
    await act(async () => {});
    expect(screen.getByText(`Hello from ${s.id}`)).toBeTruthy();
  });

  it("marks a session whose daemon is unreachable", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    const s = snap.sessions[0]!;
    mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...s, reachable: false } } });
    mock.api.orchestrator.readSession = async () => [];
    const { view } = renderWithApi(
      <SnapshotProvider>
        <WithBar>
          <SessionContent sessionId={s.id} />
        </WithBar>
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    expect(screen.getByTestId("session-unreachable")).toHaveTextContent("Unreachable");
  });

  it("shows a terminal session's terminal, not a content read (#2061 T029)", async () => {
    const mock = createMockApi();
    const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === "terminal")!;
    const read = jest.fn(async () => []);
    mock.api.orchestrator.readSession = read;
    const { view } = renderWithApi(
      <SnapshotProvider>
        <WithBar>
          <SessionContent sessionId={s.id} />
        </WithBar>
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    expect(screen.getByTestId("terminal-view")).toBeTruthy();
    expect(read).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "More session actions" })).toBeTruthy();
  });

  // #3104: the bar's dot stays still; the sidebar's rows keep their pulse.
  it("says a terminal session is Working with a still dot", async () => {
    jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(false);
    const loop = jest.spyOn(Animated, "loop");
    const mock = createMockApi();
    const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === "terminal")!;
    mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...s, state: "working" } } });
    const { view } = renderWithApi(
      <SnapshotProvider>
        <WithBar>
          <SessionContent sessionId={s.id} />
        </WithBar>
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    expect(screen.getByText("Working")).toBeTruthy();
    expect(loop).not.toHaveBeenCalled();
    jest.restoreAllMocks();
  });

  // #2630 US2 C1: the menu restarts the session so it re-reads its configuration.
  it("restarts the session from its menu, sending restart_session with the daemon and session", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    const s = snap.sessions.find((x) => x.kind === "terminal")!;
    const daemon = snap.projects.find((p) => p.id === snap.locations.find((l) => l.id === s.locationId)!.projectId)!.daemonId;
    const restart = jest.fn(async () => {});
    mock.api.orchestrator.restartSession = restart;
    const { view } = renderWithApi(
      <SnapshotProvider>
        <WithBar>
          <SessionContent sessionId={s.id} />
        </WithBar>
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    await act(async () => fireEvent.press(screen.getByTestId("session-menu")));
    expect(screen.getByText("Restart and refresh configuration")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByTestId("restart-session-action")));
    expect(restart).toHaveBeenCalledWith({ daemon, session: s.id });
  });

  // #2630 review A F4: a failed restart is about the session it was asked for.
  it("clears a failed restart's alert when another session is shown", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    const s = snap.sessions.find((x) => x.kind === "terminal")!;
    const other = snap.sessions.find((x) => x.id !== s.id)!;
    mock.api.orchestrator.restartSession = jest.fn(async () => {
      throw new Error("down");
    });
    const { view, rerender } = renderWithApi(
      <SnapshotProvider>
        <WithBar>
          <SessionContent sessionId={s.id} />
        </WithBar>
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    await act(async () => fireEvent.press(screen.getByTestId("session-menu")));
    await act(async () => fireEvent.press(screen.getByTestId("restart-session-action")));
    expect(screen.getByTestId("session-restart-failure")).toBeTruthy();
    await act(async () =>
      rerender(
        <SnapshotProvider>
          <WithBar>
            <SessionContent sessionId={other.id} />
          </WithBar>
        </SnapshotProvider>,
      ),
    );
    expect(screen.queryByTestId("session-restart-failure")).toBeNull();
  });

  it("has the restart string in English and Polish", () => {
    expect(require("../../../src/i18n/en.json")["session.restart.action"]).toBe("Restart and refresh configuration");
    expect(require("../../../src/i18n/pl.json")["session.restart.action"]).toBe("Uruchom ponownie i odśwież konfigurację");
  });
});

// #2630 T019 (US3, FR-010): the notice line renders each kind through i18n, and nothing when absent.
describe("binding notice", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));
  const cases: [BindingNotice, string][] = [
    [{ kind: "disabled" }, "MCP tools were not added: this older daemon has its tool server turned off. Updating the daemon turns it on."],
    [{ kind: "unsupported", reason: "too old" }, "MCP tools were not added: too old"],
    [{ kind: "name_taken", file: "mcp.json" }, "MCP tools were not added: mcp.json already defines an MCP server named micold."],
    [{ kind: "server_unavailable" }, "MCP tools were not added: the daemon's tool server is not running."],
    [{ kind: "write_failed", error: "disk full" }, "MCP tools were not added: the binding file could not be written (disk full)."],
    [{ kind: "unbound_at_start" }, "MCP tools were not added when it started. Restart and refresh configuration binds them."],
    [{ kind: "relay_unavailable", upstreams: ["github", "jira"] }, "Upstream credentials were not added: the relay is unavailable (github, jira). Restart and refresh configuration to retry."],
  ];
  const show = async (notice?: BindingNotice) => {
    const mock = createMockApi();
    const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === "structured")!;
    mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...s, ...(notice ? { bindingNotice: notice } : {}) } } });
    mock.api.orchestrator.readSession = async () => [];
    const { view } = renderWithApi(
      <SnapshotProvider>
        <WithBar>
          <SessionContent sessionId={s.id} />
        </WithBar>
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
  };

  it.each(cases)("renders %j", async (notice, text) => {
    await show(notice);
    expect(within(screen.getByTestId("session-binding-notice")).getByText(text)).toBeTruthy();
  });

  it("says tools are missing for a kind it does not know", async () => {
    await show({ kind: "from_a_newer_daemon" } as unknown as BindingNotice);
    expect(within(screen.getByTestId("session-binding-notice")).getByText("MCP tools were not added.")).toBeTruthy();
  });

  it("shows nothing when the session is fully bound", async () => {
    await show();
    expect(screen.queryByTestId("session-binding-notice")).toBeNull();
  });
});
