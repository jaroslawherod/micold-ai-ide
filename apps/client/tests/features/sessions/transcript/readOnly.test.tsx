// #1736 M2 (US1, FR-003 to FR-005, SC-004): a viewer's session view is read only. The transcript
// shows; the composer and its chips, the permission answers, end and rename, and the terminal are
// not mounted. Owner and operator keep them, and a role change shows or hides them in place.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { Text } from "react-native";
import { daemonId, projectId, sessionId, type CallerRole, type PermissionPrompt, type TerminalPosition } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { WhenMayChange } from "../../../../src/ui/WhenMayChange";
import { SessionContent } from "../../../../src/features/sessions/SessionContent";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { PermissionCard } from "../../../../src/features/sessions/transcript/PermissionCard";
import { TranscriptView } from "../../../../src/features/sessions/transcript/TranscriptView";
import { localeStore } from "../../../../src/i18n/localeStore";
import { WithBar } from "../../../support/bar";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);

jest.mock("@xterm/xterm", () => ({ Terminal: jest.fn(() => require("../../../support/terminal").mockTerm) }));
jest.mock("@xterm/addon-fit", () => ({ FitAddon: jest.fn(() => require("../../../support/terminal").mockFit) }));
jest.mock("@xterm/addon-unicode11", () => ({ Unicode11Addon: jest.fn(() => ({})) }));
jest.mock("@xterm/addon-web-links", () => ({ WebLinksAddon: jest.fn(() => ({})) }));
// Component tests resolve the native view; the stream that must not open is the web view's.
jest.mock("../../../../src/features/sessions/terminal/TerminalView", () => jest.requireActual("../../../../src/features/sessions/terminal/TerminalView.web"));

const ref = { daemon: daemonId("d1"), project: projectId("p1"), session: sessionId("s9") };
const CHANGERS: CallerRole[] = ["owner", "operator"];
const READERS: CallerRole[] = ["viewer", "unknown"];

function mockAs(role: CallerRole) {
  const mock = createMockApi();
  mock.control.setRole(role);
  return mock;
}

async function mount(ui: React.ReactElement, mock: ReturnType<typeof createMockApi>) {
  const { view } = renderWithApi(ui, mock);
  await view;
  await act(async () => {});
}

const toolPrompt: PermissionPrompt = { id: 5, tool_use_id: "t1", tool_name: "Bash", input_preview: '{"command":"npm test"}', ask: { kind: "tool" } };

describe("WhenMayChange", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));
  const ui = (
    <WhenMayChange fallback={<Text>read only</Text>}>
      <Text>controls</Text>
    </WhenMayChange>
  );

  it.each(CHANGERS)("renders its children for %s", async (role) => {
    await mount(ui, mockAs(role));
    expect(screen.getByText("controls")).toBeTruthy();
    expect(screen.queryByText("read only")).toBeNull();
  });

  it.each(READERS)("renders its fallback for %s", async (role) => {
    await mount(ui, mockAs(role));
    expect(screen.queryByText("controls")).toBeNull();
    expect(screen.getByText("read only")).toBeTruthy();
  });

  it("renders nothing for a viewer without a fallback", async () => {
    await mount(
      <WhenMayChange>
        <Text>controls</Text>
      </WhenMayChange>,
      mockAs("viewer"),
    );
    expect(screen.queryByText("controls")).toBeNull();
  });
});

describe("a viewer's transcript view", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));
  const transcript = <TranscriptView daemon={ref.daemon} project={ref.project} sessionId={ref.session} />;

  it("mounts no composer, model, effort or mode chip", async () => {
    await mount(transcript, mockAs("viewer"));
    expect(screen.getByTestId("transcript-view")).toBeTruthy();
    expect(screen.queryByTestId("composer-input")).toBeNull();
    expect(screen.queryByLabelText("Prompt")).toBeNull();
    for (const chip of ["model-chip", "effort-chip", "mode-chip", "composer-attach", "composer-menu"]) expect(screen.queryByTestId(chip)).toBeNull();
  });

  it.each(CHANGERS)("keeps the composer for %s", async (role) => {
    await mount(transcript, mockAs(role));
    expect(screen.getByTestId("composer-input")).toBeTruthy();
    expect(screen.getByTestId("model-chip")).toBeTruthy();
  });

  it("shows the composer when the viewer is raised to operator, and hides it again on a demotion, without a remount", async () => {
    const mock = mockAs("viewer");
    await mount(transcript, mock);
    const view = screen.getByTestId("transcript-view");
    expect(screen.queryByTestId("composer-input")).toBeNull();
    await act(async () => mock.control.setRole("operator"));
    expect(screen.getByTestId("composer-input")).toBeTruthy();
    expect(screen.getByTestId("transcript-view")).toBe(view);
    await act(async () => mock.control.setRole("viewer"));
    expect(screen.queryByTestId("composer-input")).toBeNull();
  });
});

describe("a viewer's permission card", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));
  const card = <PermissionCard daemon={ref.daemon} sessionId={ref.session} held={{ prompt: toolPrompt, resolution: null }} enabled />;

  it("shows the request as text with no allow or deny", async () => {
    await mount(card, mockAs("viewer"));
    expect(screen.getByTestId("permission-card")).toBeTruthy();
    expect(screen.getByText("Bash asks for permission")).toBeTruthy();
    expect(screen.getByText('{"command":"npm test"}')).toBeTruthy();
    for (const id of ["permission-allow", "permission-deny", "permission-message"]) expect(screen.queryByTestId(id)).toBeNull();
  });

  it.each(CHANGERS)("keeps allow and deny for %s", async (role) => {
    await mount(card, mockAs(role));
    expect(screen.getByTestId("permission-allow")).toBeTruthy();
    expect(screen.getByTestId("permission-deny")).toBeTruthy();
  });
});

describe("a viewer's session view", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  async function openSession(role: CallerRole, kind: "structured" | "terminal") {
    const mock = mockAs(role);
    const opened: { session: string; from?: TerminalPosition }[] = [];
    const real = mock.api.orchestrator.openTerminal.bind(mock.api.orchestrator);
    mock.api.orchestrator.openTerminal = (r, from) => {
      opened.push({ session: r.session, ...(from ? { from } : {}) });
      return real(r, from);
    };
    // A session that is not the worktree's default one, so rename is offered to who may change.
    const snap = await mock.api.orchestrator.getSnapshot();
    const s = snap.sessions.find((x) => x.kind === kind && !snap.locations.find((l) => l.id === x.locationId)!.isDefault)!;
    await mount(
      <WithBar>
        <SnapshotProvider>
          <SessionContent sessionId={s.id} />
        </SnapshotProvider>
      </WithBar>,
      mock,
    );
    return { mock, opened, id: s.id };
  }

  it("shows the transcript with no composer, end or rename", async () => {
    const { id } = await openSession("viewer", "structured");
    expect(screen.getByTestId("transcript-view")).toBeTruthy();
    expect(screen.getByText(`Hello from ${id}`)).toBeTruthy();
    expect(screen.queryByLabelText("Prompt")).toBeNull();
    // The menu has what only reads (#3141: every role may see token use), and nothing that changes.
    await act(async () => void fireEvent.press(screen.getByRole("button", { name: "More session actions" })));
    expect(screen.getByTestId("token-use-action")).toBeTruthy();
    expect(screen.queryByTestId("restart-session-action")).toBeNull();
    expect(screen.queryByTestId("end-session-action")).toBeNull();
    expect(screen.queryByTestId("rename-session-action")).toBeNull();
  });

  it.each(CHANGERS)("keeps the session actions for %s", async (role) => {
    await openSession(role, "structured");
    expect(screen.getByRole("button", { name: "More session actions" })).toBeTruthy();
  });

  it("shows the read-only notice instead of a terminal opened straight on its route, and opens no terminal stream", async () => {
    const { opened } = await openSession("viewer", "terminal");
    expect(screen.getByTestId("read-only-notice")).toBeTruthy();
    expect(screen.queryByTestId("terminal-view")).toBeNull();
    expect(opened).toEqual([]);
  });

  it.each(CHANGERS)("opens the terminal for %s", async (role) => {
    const { opened, id } = await openSession(role, "terminal");
    expect(screen.getByTestId("terminal-view")).toBeTruthy();
    expect(screen.queryByTestId("read-only-notice")).toBeNull();
    expect(opened.map((o) => o.session)).toContain(id);
  });
});
