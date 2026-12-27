// #2989 FR-001, FR-014 (contracts/desk-ui.md *Addresses*): the main address. A saved address of a session,
// a worktree's Changes or Runs, or a file leads to "All sessions" with the same query.
import React from "react";
import { act, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import Index from "../../app/(app)/index";
import { localeStore } from "../../src/i18n/localeStore";
import { pressEscape } from "../support/escape";
import { loadPage, routerCalls } from "../support/mockRouter";
import { renderWithApi } from "../support/renderWithApi";

jest.mock("expo-router", () => require("../support/mockRouter").expoRouter);
// No DOM here: the page's handlers are called as its keydown listener would (tests/platform/shortcuts.test.ts).
const mockKeys: { on: Record<string, (() => void) | undefined> } = { on: {} };
jest.mock("../../src/platform/shortcuts", () => ({
  ...jest.requireActual("../../src/platform/shortcuts"),
  useShortcuts: (handlers: Record<string, () => void>) => void (mockKeys.on = handlers),
}));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
});

async function open(params: Record<string, string>) {
  loadPage(params);
  await renderWithApi(<Index />).view;
  await act(async () => {});
}

it.each([[{ session: "s1" }], [{ changes: "l1", file: "src/a.ts" }], [{ runs: "l1" }], [{ file: "a" }], [{ session: "s1", x: "1", "mock-daemons": "offline" }]])(
  "is replaced by /sessions with the same query for %j",
  async (params) => {
    await open(params);
    expect(routerCalls.replace.mock.calls).toEqual([[{ pathname: "/sessions", params }]]);
    expect(routerCalls.push).not.toHaveBeenCalled();
  },
);

describe("without one of these", () => {
  const PROJECT = "remote:github.com/acme-org/app";

  async function desk() {
    const mock = createMockApi();
    const { id } = await mock.api.orchestrator.createCoordinator("alpha", [PROJECT]);
    loadPage({}, "/");
    await renderWithApi(<Index />, mock).view;
    await act(async () => {});
    return { mock, id };
  }
  const key = (id: string) => act(async () => void mockKeys.on[id]!());

  it("opens the desk and names its coordinator in the address", async () => {
    const { id } = await desk();
    expect(screen.getByTestId("desk")).toBeTruthy();
    expect(routerCalls.replace).toHaveBeenCalledWith({ pathname: "/coordinator", params: { id } });
  });

  // FR-014: the page's shortcuts work on the desk, and a session opens under "All sessions".
  it("opens the switcher, the sheet and New session, and steps to a session", async () => {
    const { mock } = await desk();
    await key("switcher");
    expect(screen.getByTestId("quick-switcher")).toBeTruthy();
    await pressEscape();
    await key("sheet");
    expect(screen.getByTestId("shortcut-sheet")).toBeTruthy();
    await pressEscape();
    await key("next");
    const [[href]] = routerCalls.push.mock.calls as [[{ pathname: string; params: { session: string } }]];
    expect(href.pathname).toBe("/sessions");
    expect((await mock.api.orchestrator.getSnapshot()).sessions.map((s) => s.id)).toContain(href.params.session);
  });

  it("Alt+N opens New session, or says that no daemon is online", async () => {
    const { mock } = await desk();
    const { daemons } = await mock.api.orchestrator.getSnapshot();
    await act(async () => mock.control.pushBatch(daemons.map((value) => ({ kind: "upsert" as const, entity: { type: "daemon" as const, value: { ...value, status: "offline" as const } } }))));
    await key("newSession");
    expect(screen.getByTestId("no-daemon-toast")).toHaveTextContent(/daemon/);
    expect(screen.queryByTestId("new-session-dialog")).toBeNull();
    await act(async () => mock.control.pushBatch(daemons.map((value) => ({ kind: "upsert" as const, entity: { type: "daemon" as const, value } }))));
    await key("newSession");
    expect(screen.getByTestId("new-session-dialog")).toBeTruthy();
  });
});
