// #1953 T010 (US1, FR-001, FR-005, FR-011, FR-014): the Users section: rows, role change, removal
// through a confirmation naming the user, the last-owner sentence, the `unknown_user` refresh, the
// empty state, the card layout below 600 px, the owner-only entry and the not-allowed deep link.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { ApiError } from "@micold/protocol";
import { SettingsPage } from "../../../src/features/platform/settings/SettingsPage";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";
import { checkRead, expectFailed, holdFirst } from "../../support/reads";
import { openPanels, openSections } from "../../support/settings";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: jest.fn() }));
const dims = require("react-native/Libraries/Utilities/useWindowDimensions").default as jest.Mock;
jest.setTimeout(20_000);

const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const settle = () => act(async () => {});

async function openUsers(mock = createMockApi(), width = 900) {
  dims.mockReturnValue({ width, height: 900, scale: 1, fontScale: 1 });
  return openSections(["users"], mock);
}

const page = (section?: "users") => (
  <SnapshotProvider>
    <SettingsPage section={section} onSection={jest.fn()} onBack={jest.fn()} />
  </SnapshotProvider>
);

describe("Users section (#1953 US1)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("lists each active user with name, role and identities", async () => {
    await openUsers();
    const owner = within(screen.getByTestId("user-row-owner"));
    expect(owner.getAllByText("Owner").length).toBeGreaterThan(0);
    expect(owner.getByRole("radio", { name: "Owner" })).toBeChecked();
    expect(screen.getByTestId("user-identity-owner-0")).toHaveTextContent("github: owner@example.com");
    const second = within(screen.getByTestId("user-row-u2"));
    expect(second.getByText("Ada Lovelace")).toBeTruthy();
    expect(second.getByRole("radio", { name: "Viewer" })).toBeChecked();
    expect(screen.getByTestId("user-identity-u2-0")).toHaveTextContent("google: u2@example.com · not verified");
  });

  it("changes a role and shows it", async () => {
    const mock = await openUsers();
    await press(within(screen.getByTestId("user-row-u2")).getByRole("radio", { name: "Operator" }));
    await waitFor(() => expect(within(screen.getByTestId("user-row-u2")).getByRole("radio", { name: "Operator" })).toBeChecked());
    expect((await mock.api.orchestrator.listUsers()).find((u) => u.id === "u2")?.role).toBe("operator");
  });

  it("removes a user only after a confirmation that names them", async () => {
    const mock = await openUsers();
    await press(screen.getByRole("button", { name: "Remove Ada Lovelace" }));
    expect(screen.getByTestId("users-remove-dialog-body")).toHaveTextContent(/Remove Ada Lovelace\?/);
    expect(screen.getByTestId("user-row-u2")).toBeTruthy();
    await press(screen.getByTestId("users-remove-dialog-cancel"));
    expect(screen.queryByTestId("users-remove-dialog")).toBeNull();
    expect((await mock.api.orchestrator.listUsers()).length).toBe(2);
    await press(screen.getByRole("button", { name: "Remove Ada Lovelace" }));
    await press(screen.getByTestId("users-remove-dialog-confirm"));
    await waitFor(() => expect(screen.queryByTestId("user-row-u2")).toBeNull());
    expect(screen.queryByTestId("users-remove-dialog")).toBeNull();
  });

  it("says in words that the last owner cannot be changed, for a demotion and a removal", async () => {
    await openUsers();
    await press(within(screen.getByTestId("user-row-owner")).getByRole("radio", { name: "Viewer" }));
    expect(await screen.findByTestId("settings-users-failure")).toHaveTextContent("The last owner cannot be changed.");
    expect(within(screen.getByTestId("user-row-owner")).getByRole("radio", { name: "Owner" })).toBeChecked();
    await press(screen.getByRole("button", { name: "Remove Owner" }));
    await press(screen.getByTestId("users-remove-dialog-confirm"));
    expect(await screen.findByTestId("users-remove-dialog-failure")).toHaveTextContent("The last owner cannot be changed.");
    expect(screen.getByTestId("user-row-owner")).toBeTruthy();
  });

  it("reads the list again when the user is already gone (unknown_user)", async () => {
    const mock = await openUsers();
    await act(async () => mock.api.orchestrator.removeUser("u2"));
    await press(within(screen.getByTestId("user-row-u2")).getByRole("radio", { name: "Operator" }));
    await waitFor(() => expect(screen.queryByTestId("user-row-u2")).toBeNull());
    expect(screen.getByText("That user no longer exists.")).toBeTruthy();
  });

  it("shows an empty state when no user is listed", async () => {
    const mock = createMockApi();
    jest.spyOn(mock.api.orchestrator, "listUsers").mockResolvedValue([]);
    await openUsers(mock);
    expect(screen.getByText("No users.")).toBeTruthy();
  });

  it("says the orchestrator does not offer user management when it predates the read", async () => {
    const mock = createMockApi();
    jest.spyOn(mock.api.orchestrator, "listUsers").mockRejectedValue(new ApiError("unknown_type"));
    await openUsers(mock);
    expect(screen.getByTestId("settings-users-unavailable")).toHaveTextContent(/does not offer user management/);
  });

  it("lays each row out as a card below 600 px and in a line from 600 px", async () => {
    await openUsers(createMockApi(), 360);
    expect(StyleSheet.flatten(screen.getByTestId("user-row-u2-layout").props.style).flexDirection).toBe("column");
  });

  it("lays each row out in a line when wide", async () => {
    await openUsers(createMockApi(), 900);
    expect(StyleSheet.flatten(screen.getByTestId("user-row-u2-layout").props.style).flexDirection).toBe("row");
  });

  // #3109 (FR-007).
  it("asks for the list once, however often it is opened", async () => {
    const mock = createMockApi();
    const list = jest.spyOn(mock.api.orchestrator, "listUsers");
    dims.mockReturnValue({ width: 900, height: 900, scale: 1, fontScale: 1 });
    const { show } = await openPanels("users", mock);
    await show("account");
    await show("users");
    expect(list).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId("user-row-u2")).toBeTruthy();
  });

  it("asks again when it is opened after a failure, and says why until then", async () => {
    const mock = createMockApi();
    const list = jest.spyOn(mock.api.orchestrator, "listUsers").mockRejectedValueOnce(new ApiError("timeout"));
    dims.mockReturnValue({ width: 900, height: 900, scale: 1, fontScale: 1 });
    const { show } = await openPanels("users", mock);
    expect(screen.getByRole("alert")).toBeTruthy();
    await show("account");
    expect(list).toHaveBeenCalledTimes(1);
    await show("users");
    expect(list).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByTestId("user-row-u2")).toBeTruthy();
  });

  it("keeps the list while it is read again, also when that fails, which it says", async () => {
    const mock = await openUsers();
    let fail!: () => void;
    jest.spyOn(mock.api.orchestrator, "listUsers").mockReturnValueOnce(new Promise((_, reject) => (fail = () => reject(new ApiError("timeout")))));
    await press(within(screen.getByTestId("user-row-u2")).getByRole("radio", { name: "Operator" }));
    expect(screen.getByTestId("user-row-u2")).toBeTruthy();
    await act(async () => fail());
    expect(screen.getByTestId("user-row-u2")).toBeTruthy();
    expect(screen.getByRole("alert")).toBeTruthy();
  });

  it("offers the Users tab to an owner without asking for the list, which its panel does (#3109 FR-002)", async () => {
    const mock = createMockApi();
    const list = jest.spyOn(mock.api.orchestrator, "listUsers");
    dims.mockReturnValue({ width: 900, height: 900, scale: 1, fontScale: 1 });
    await renderWithApi(page(), mock).view;
    await settle();
    expect(screen.getByTestId("settings-section-users")).toBeTruthy();
    expect(list).not.toHaveBeenCalled();
  });

  it("opens Users for an owner at its address", async () => {
    dims.mockReturnValue({ width: 900, height: 900, scale: 1, fontScale: 1 });
    const owner = renderWithApi(page("users"));
    await owner.view;
    await settle();
    expect(screen.getByTestId("settings-section-users")).toBeTruthy();
    expect(screen.getByTestId("settings-users")).toBeTruthy();
  });
});

describe("Users section for a user who is not an owner (#1953 FR-011)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("tells an operator at its address that it is not allowed, with no tab, none selected and no request (#3109 FR-001)", async () => {
    const mock = createMockApi();
    mock.control.setRole("operator");
    const list = jest.spyOn(mock.api.orchestrator, "listUsers");
    dims.mockReturnValue({ width: 900, height: 900, scale: 1, fontScale: 1 });
    await renderWithApi(page("users"), mock).view;
    await settle();
    expect(screen.queryByTestId("settings-section-users")).toBeNull();
    expect(screen.getAllByRole("tab").length).toBeGreaterThan(0);
    expect(screen.queryAllByRole("tab", { selected: true })).toEqual([]);
    expect(screen.getByTestId("settings-users-forbidden")).toHaveTextContent("Only an owner can manage users.");
    expect(screen.getByTestId("settings-panel-users").props["aria-label"]).toBe("Users");
    expect(list).not.toHaveBeenCalled();
  });

  it("takes the tab and the list away from an owner made an operator, and the tabs from one made a viewer", async () => {
    const mock = createMockApi();
    dims.mockReturnValue({ width: 900, height: 900, scale: 1, fontScale: 1 });
    await renderWithApi(page("users"), mock).view;
    await settle();
    expect(screen.getByTestId("settings-users")).toBeTruthy();
    await act(async () => mock.control.setRole("operator"));
    expect(screen.queryByTestId("settings-section-users")).toBeNull();
    expect(screen.queryByTestId("settings-users", { includeHiddenElements: true })).toBeNull();
    expect(screen.getByTestId("settings-users-forbidden")).toBeTruthy();
    await act(async () => mock.control.setRole("viewer"));
    expect(screen.queryByTestId("settings-index")).toBeNull();
    expect(screen.queryByTestId("settings-panel-users", { includeHiddenElements: true })).toBeNull();
    expect(screen.getByTestId("read-only-notice")).toBeTruthy();
  });

  it("shows the orchestrator's own refusal of the list", async () => {
    const mock = createMockApi();
    mock.control.setOwner(false);
    dims.mockReturnValue({ width: 900, height: 900, scale: 1, fontScale: 1 });
    await renderWithApi(page("users"), mock).view;
    await settle();
    expect(screen.getByTestId("settings-users-forbidden")).toHaveTextContent("Only an owner can manage users.");
    expect(screen.queryByTestId("settings-users")).toBeNull();
  });
});

// #3109 (FR-007, FR-008).
describe("the wait for the users and its failure", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    dims.mockReturnValue({ width: 900, height: 900, scale: 1, fontScale: 1 });
  });

  it("show in place of the list", async () => {
    await checkRead({ section: "users", method: "listUsers", note: "settings-users", name: "Users", ready: () => screen.queryByTestId("user-row-u2") });
  });

  it("leave a list that could not be read again on screen, and it is asked for when Users is opened again", async () => {
    const mock = createMockApi();
    const { show } = await openPanels("users", mock);
    const read = holdFirst(mock, "listUsers");
    await press(within(screen.getByTestId("user-row-u2")).getByRole("radio", { name: "Operator" }));
    expect(screen.queryByTestId("settings-users-loading")).toBeNull();
    await read.fail();
    expectFailed("settings-users", "Users");
    await show("account");
    const again = holdFirst(mock, "listUsers");
    const asked = again.calls();
    await show("users");
    expect(again.calls()).toBe(asked + 1);
    expect(screen.getByTestId("user-row-u2")).toBeTruthy();
    expect(screen.queryByTestId("settings-users-loading")).toBeNull();
    await again.answer();
    expect(screen.queryByTestId("settings-users-failed")).toBeNull();
    expect(within(screen.getByTestId("user-row-u2")).getByRole("radio", { name: "Operator" })).toBeChecked();
  });
});
