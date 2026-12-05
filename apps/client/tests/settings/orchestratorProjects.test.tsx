// #2126 T030 (US3, FR-005, SC-001): the orchestrator's project registry in Settings: each project
// shows its token, the user maps it to a named token or to none, and edits its placements; with no
// daemon connected. Every string in en and pl.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { SettingsDialog } from "../../src/features/settings/SettingsDialog";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

jest.setTimeout(20_000);
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const type = (label: string, text: string) => act(async () => fireEvent.changeText(screen.getByLabelText(label), text));
const APP = "remote:github.com/acme-org/app";

async function openSettings(mock = createMockApi()) {
  await mock.api.orchestrator.addGithubToken("a", "github_pat_a", null);
  await mock.api.orchestrator.addGithubToken("b", "github_pat_b", null);
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SettingsDialog visible onDismiss={() => undefined} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return mock;
}

describe("orchestrator project registry (#2126 M4)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("maps a project to a token, changes it and clears it", async () => {
    const mock = await openSettings();
    const update = jest.spyOn(mock.api.orchestrator, "updateProject");
    const row = () => screen.getByTestId(`orchestrator-project-${APP}`);
    expect(row()).toHaveTextContent(/app · No token/);
    await press(screen.getByRole("button", { name: "Use token a for app" }));
    expect(update).toHaveBeenLastCalledWith(APP, { token: expect.stringMatching(/.+/) });
    expect(row()).toHaveTextContent(/app · Token: a/);
    expect(screen.getByTestId("orchestrator-token-a")).toHaveTextContent(/Used by: remote:github\.com\/acme-org\/app/);
    await press(screen.getByRole("button", { name: "Use token b for app" }));
    expect(row()).toHaveTextContent(/Token: b/);
    await press(screen.getByRole("button", { name: "No token for app" }));
    expect(update).toHaveBeenLastCalledWith(APP, { token: null });
    expect(row()).toHaveTextContent(/app · No token/);
  });

  it("adds a project by its identity", async () => {
    await openSettings();
    await type("Project identity", "remote:github.com/acme-org/tool");
    await press(screen.getByRole("button", { name: "Add project" }));
    expect(screen.getByTestId("orchestrator-project-remote:github.com/acme-org/tool")).toHaveTextContent(/tool · No token/);
    expect(screen.getByLabelText("Project identity").props.value).toBe("");
  });

  it("adds and removes a placement", async () => {
    await openSettings();
    await type("Daemon for app", "d1");
    await type("Path on d1 for app", "/srv/app");
    await press(screen.getByRole("button", { name: "Add placement for app" }));
    const row = screen.getByTestId(`orchestrator-project-${APP}`);
    expect(within(row).getByText("d1 · /srv/app")).toBeTruthy();
    await press(screen.getByRole("button", { name: "Remove placement d1 for app" }));
    expect(within(row).queryByText("d1 · /srv/app")).toBeNull();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await openSettings();
    expect(screen.getByTestId(`orchestrator-project-${APP}`)).toHaveTextContent(/app · Brak tokenu/);
    expect(screen.getByRole("button", { name: "Użyj tokenu a dla app" })).toBeTruthy();
  });
});

// #2175 T107a (US13, FR-044, FR-045, FR-047, FR-048): a project's environment allowlist, the
// received-names view and the upgrade notice, in en and pl.
describe("environment allowlist (#2175)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("adds a name, trims it and removes it again", async () => {
    const mock = await openSettings();
    const update = jest.spyOn(mock.api.orchestrator, "updateProject");
    await type("Variable name for app", "  SECRET_PROBE ");
    await press(screen.getByRole("button", { name: "Add variable to app" }));
    expect(update).toHaveBeenLastCalledWith(APP, { envAllowlist: ["SECRET_PROBE"] });
    const row = screen.getByTestId(`env-allowlist-app`);
    expect(within(row).getByText("SECRET_PROBE")).toBeTruthy();
    expect(screen.getByLabelText("Variable name for app").props.value).toBe("");
    await press(screen.getByRole("button", { name: "Remove SECRET_PROBE from app" }));
    expect(update).toHaveBeenLastCalledWith(APP, { envAllowlist: [] });
    expect(within(screen.getByTestId(`env-allowlist-app`)).queryByText("SECRET_PROBE")).toBeNull();
  });

  it("shows the refusal of a reserved or malformed name in its own words and keeps the field", async () => {
    await openSettings();
    await type("Variable name for app", "GH_TOKEN");
    await press(screen.getByRole("button", { name: "Add variable to app" }));
    expect(screen.getByText(/set by the daemon or carries a credential/)).toBeTruthy();
    expect(screen.getByLabelText("Variable name for app").props.value).toBe("GH_TOKEN");
    await type("Variable name for app", "1BAD");
    await press(screen.getByRole("button", { name: "Add variable to app" }));
    expect(screen.getByText(/letters, digits and underscores/)).toBeTruthy();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await openSettings();
    expect(screen.getByRole("button", { name: "Dodaj zmienną do app" })).toBeTruthy();
    await type("Nazwa zmiennej dla app", "GH_TOKEN");
    await press(screen.getByRole("button", { name: "Dodaj zmienną do app" }));
    expect(screen.getByText(/niesie poświadczenie/)).toBeTruthy();
  });
});
