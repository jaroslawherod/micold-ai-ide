// #1953 T019 (US2, FR-002, FR-006, FR-016, SC-004): the invites in the Users section: the form (role,
// email or an unaddressed link, a week by default), the link shown once through CopyField and gone
// after the dialog closes, no logger receiving it, the list with open, redeemed and expired invites,
// and the refusal sentences.
import React from "react";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { ApiError, type InviteSummary } from "@micold/protocol";
import { SettingsSections } from "../../src/features/settings/SettingsPage";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

jest.mock("expo-router", () => require("../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: jest.fn() }));
const dims = require("react-native/Libraries/Utilities/useWindowDimensions").default as jest.Mock;
jest.setTimeout(20_000);

const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const settle = () => act(async () => {});

async function openInvites(mock = createMockApi()) {
  dims.mockReturnValue({ width: 900, height: 900, scale: 1, fontScale: 1 });
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SettingsSections sections={["users"]} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await settle();
  return mock;
}

const typeEmail = (text: string) => act(async () => fireEvent.changeText(screen.getByLabelText("Email"), text));
const invite = (over: Partial<InviteSummary>): InviteSummary => ({
  id: "i",
  role: "viewer",
  createdBy: "owner",
  createdAt: 1_700_000_000,
  expiresAt: 1_700_100_000,
  redeemed: false,
  expired: false,
  ...over,
});

describe("Invites (#1953 US2)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("creates an invite with a role and an email, a week by default, and lists it open without a token", async () => {
    const mock = await openInvites();
    const create = jest.spyOn(mock.api.orchestrator, "createInvite");
    expect(within(screen.getByTestId("invite-lifetime")).getByRole("radio", { name: "1 week" })).toBeChecked();
    expect(screen.queryByLabelText(/GitHub/i)).toBeNull();
    await press(within(screen.getByTestId("invite-role")).getByRole("radio", { name: "Operator" }));
    await typeEmail("new@example.com");
    await press(screen.getByRole("button", { name: "Create invite" }));
    expect(create).toHaveBeenCalledWith({ role: "operator", ttlSeconds: 604_800, email: "new@example.com" });
    const row = await screen.findByTestId("invite-row-i1");
    expect(row).toHaveTextContent(/^Operator · new@example.com · Open/);
    expect(row).not.toHaveTextContent(/inv_/);
  });

  it("offers an unaddressed link, so the email is optional", async () => {
    const mock = await openInvites();
    const create = jest.spyOn(mock.api.orchestrator, "createInvite");
    await press(within(screen.getByTestId("invite-address")).getByRole("radio", { name: "Anyone with a verified sign-in" }));
    expect(screen.queryByLabelText("Email")).toBeNull();
    await press(within(screen.getByTestId("invite-lifetime")).getByRole("radio", { name: "1 day" }));
    await press(screen.getByRole("button", { name: "Create invite" }));
    expect(create).toHaveBeenCalledWith({ role: "viewer", ttlSeconds: 86_400 });
    expect(await screen.findByTestId("invite-row-i1")).toHaveTextContent(/^Viewer · any verified identity · Open/);
  });

  it("shows the link once with a copy control, and drops it when the dialog closes; no logger gets it", async () => {
    const spies = (["log", "info", "warn", "error", "debug"] as const).map((m) => jest.spyOn(console, m).mockImplementation(() => {}));
    await openInvites();
    await typeEmail("a@example.com");
    await press(screen.getByRole("button", { name: "Create invite" }));
    const link = await screen.findByTestId("invite-link-value");
    expect(link).toHaveTextContent(/\?invite=inv_mock1$/);
    expect(screen.getByRole("button", { name: "Copy Invite link" })).toBeTruthy();
    await press(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByTestId("invite-link-value")).toBeNull();
    expect(screen.queryByText(/inv_mock1/)).toBeNull();
    expect(screen.getByTestId("invite-row-i1")).not.toHaveTextContent(/inv_mock1/);
    for (const spy of spies) {
      expect(JSON.stringify(spy.mock.calls)).not.toContain("inv_mock1");
      spy.mockRestore();
    }
  });

  it("lists open, redeemed and expired invites, each marked and none with a copy control", async () => {
    const mock = createMockApi();
    jest.spyOn(mock.api.orchestrator, "listInvites").mockResolvedValue([
      invite({ id: "a", email: "a@x.test" }),
      invite({ id: "b", redeemed: true, role: "operator" }),
      invite({ id: "c", expired: true, role: "owner", email: "c@x.test" }),
    ]);
    await openInvites(mock);
    expect(screen.getByTestId("invite-row-a")).toHaveTextContent(/^Viewer · a@x.test · Open/);
    expect(screen.getByTestId("invite-row-b")).toHaveTextContent(/^Operator · any verified identity · Redeemed/);
    expect(screen.getByTestId("invite-row-c")).toHaveTextContent(/^Owner · c@x.test · Expired/);
    expect(screen.queryByRole("button", { name: /^Copy/ })).toBeNull();
  });

  it("says in words when the email or the lifetime is refused, and creates nothing", async () => {
    const mock = await openInvites();
    await typeEmail("nobody");
    await press(screen.getByRole("button", { name: "Create invite" }));
    expect(await screen.findByTestId("settings-invites-failure")).toHaveTextContent("That is not a valid email address.");
    jest.spyOn(mock.api.orchestrator, "createInvite").mockRejectedValue(new ApiError("refused", "invalid_ttl"));
    await typeEmail("a@example.com");
    await press(screen.getByRole("button", { name: "Create invite" }));
    await waitFor(() => expect(screen.getByTestId("settings-invites-failure")).toHaveTextContent("An invite lives from 1 minute to 30 days."));
    expect(screen.getByText("No invites.")).toBeTruthy();
    expect(screen.queryByTestId("invite-link-value")).toBeNull();
  });

  it("shows nothing for a user who is not an owner", async () => {
    const mock = createMockApi();
    mock.control.setOwner(false);
    await openInvites(mock);
    expect(screen.queryByTestId("settings-invites")).toBeNull();
  });
});
