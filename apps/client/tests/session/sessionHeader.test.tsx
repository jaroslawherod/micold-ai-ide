// 2174 T025 (US8 scenario 5, FR-029): a terminal session's Paste action sits in the session header
// row, beside its title, and pastes into that session's terminal; an agent session has none, nor a
// terminal whose view registered no paste (the native view; Review A M1b F5).
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { SessionContent } from "../../src/features/session/SessionContent";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { registerPaste } from "../../src/features/terminal/paste";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

async function open(kind: "terminal" | "structured") {
  const mock = createMockApi();
  const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === kind)!;
  mock.api.orchestrator.readSession = async () => [];
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SessionContent sessionId={s.id} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return s.id;
}

describe("session header", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("puts a terminal session's Paste action in the header row, pasting into its terminal", async () => {
    const id = await open("terminal");
    const header = screen.getByTestId("session-header");
    expect(within(header).getByTestId("session-title")).toBeTruthy();
    const pasted = jest.fn();
    let off: () => void = () => undefined;
    await act(async () => void (off = registerPaste(id, pasted)));
    await act(async () => fireEvent.press(within(header).getByRole("button", { name: "Paste" })));
    await act(async () => off());
    expect(pasted).toHaveBeenCalledTimes(1);
  });

  it("shows no Paste action while the terminal's view registered none", async () => {
    await open("terminal");
    expect(within(screen.getByTestId("session-header")).queryByRole("button", { name: "Paste" })).toBeNull();
  });

  it("shows no Paste action for an agent session", async () => {
    await open("structured");
    expect(within(screen.getByTestId("session-header")).queryByRole("button", { name: "Paste" })).toBeNull();
  });

  it("names Paste in Polish", async () => {
    localeStore.getState().setLocale("pl");
    const id = await open("terminal");
    let off: () => void = () => undefined;
    await act(async () => void (off = registerPaste(id, jest.fn())));
    expect(within(screen.getByTestId("session-header")).getByRole("button", { name: "Wklej" })).toBeTruthy();
    await act(async () => off());
  });
});

// #2175 T107a (US13, FR-047): the session view lists the names of the allowlisted variables it
// received, never values, and nothing when it received none.
describe("received environment names", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("lists the names the session received", async () => {
    const mock = createMockApi();
    const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === "terminal")!;
    mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...s, envReceived: ["SECRET_PROBE", "OTHER"] } } });
    mock.api.orchestrator.readSession = async () => [];
    const { view } = renderWithApi(
      <SnapshotProvider>
        <SessionContent sessionId={s.id} />
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    expect(screen.getByTestId("session-env-received")).toHaveTextContent("Environment received: SECRET_PROBE, OTHER");
  });

  it("shows nothing for a session that received none", async () => {
    await open("terminal");
    expect(screen.queryByTestId("session-env-received")).toBeNull();
  });
});
