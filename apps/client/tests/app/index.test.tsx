// #2989 FR-001, FR-014 (contracts/desk-ui.md *Addresses*): the main address. A saved address of a session,
// a worktree's Changes or Runs, or a file leads to "All sessions" with the same query.
import React from "react";
import { act } from "@testing-library/react-native";
import Index from "../../app/(app)/index";
import { localeStore } from "../../src/i18n/localeStore";
import { loadPage, routerCalls } from "../support/mockRouter";
import { renderWithApi } from "../support/renderWithApi";

jest.mock("expo-router", () => require("../support/mockRouter").expoRouter);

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
