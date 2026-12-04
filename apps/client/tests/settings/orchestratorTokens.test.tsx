// #2126 T004: the orchestrator's GitHub tokens section: add (field cleared, value never shown),
// duplicate refusal, replace, and a removal that names the projects that lose their token first.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { ApiError } from "@micold/protocol";
import { SettingsDialog } from "../../src/features/settings/SettingsDialog";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

jest.setTimeout(20_000);
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const type = (label: string, text: string) => act(async () => fireEvent.changeText(screen.getByLabelText(label), text));

async function openSettings(mock = createMockApi()) {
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

async function addToken(name: string, value: string, owner = "") {
  await type("Token name", name);
  await type("Token value", value);
  await type("Repository owner (optional)", owner);
  await press(screen.getByRole("button", { name: "Add token" }));
}

describe("orchestrator GitHub tokens (#2126)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("adds a token, clears the value and never shows it, and shows the owner", async () => {
    const mock = await openSettings();
    expect(screen.getByText("No tokens yet.")).toBeTruthy();
    expect(screen.getByTestId("settings-orchestrator-tokens-security")).toHaveTextContent(/only the orchestrator's own user can read/);
    await addToken("acme", "github_pat_secret1", "acme-org");
    expect(screen.getByTestId("orchestrator-token-acme")).toHaveTextContent(/acme · for acme-org · Saved/);
    expect(screen.getByLabelText("Token value").props.value).toBe("");
    expect(screen.getByLabelText("Token name").props.value).toBe("");
    expect(JSON.stringify(screen.toJSON())).not.toContain("github_pat_secret1");
    expect((await mock.api.orchestrator.listGithubTokens()).map((t) => t.name)).toEqual(["acme"]);
  });

  it("refuses a duplicate name, says why and keeps what was typed", async () => {
    await openSettings();
    await addToken("acme", "github_pat_a");
    await addToken("acme", "github_pat_b");
    expect(screen.getByRole("alert")).toHaveTextContent("A token of this name already exists.");
    expect(screen.getByLabelText("Token name").props.value).toBe("acme");
    expect(screen.getAllByTestId(/^orchestrator-token-acme$/)).toHaveLength(1);
  });

  it("replaces a token's value without showing it", async () => {
    const mock = await openSettings();
    await addToken("acme", "github_pat_a");
    const replace = jest.spyOn(mock.api.orchestrator, "replaceGithubToken");
    await press(screen.getByRole("button", { name: "Replace token acme" }));
    await type("New value for acme", "github_pat_new");
    await press(screen.getByRole("button", { name: "Save token acme" }));
    expect(replace).toHaveBeenCalledWith(expect.any(String), "github_pat_new", null);
    expect(screen.queryByLabelText("New value for acme")).toBeNull();
    expect(JSON.stringify(screen.toJSON())).not.toContain("github_pat_new");
  });

  it("names the projects that lose their token and removes it only once confirmed", async () => {
    const mock = await openSettings();
    await addToken("acme", "github_pat_a");
    const remove = jest
      .spyOn(mock.api.orchestrator, "removeGithubToken")
      .mockResolvedValueOnce({ kind: "confirm", projects: ["remote:github.com/acme/app"] });
    await press(screen.getByRole("button", { name: "Remove token acme" }));
    expect(screen.getByTestId("orchestrator-token-confirm")).toHaveTextContent(
      /Removing acme leaves these projects without a token: remote:github\.com\/acme\/app/,
    );
    expect(remove).toHaveBeenLastCalledWith(expect.any(String), false);
    await press(screen.getByRole("button", { name: "Remove anyway" }));
    expect(remove).toHaveBeenLastCalledWith(expect.any(String), true);
    expect(screen.queryByTestId("orchestrator-token-acme")).toBeNull();
    expect(screen.getByText("No tokens yet.")).toBeTruthy();
  });

  it("says a reader may not change tokens (forbidden)", async () => {
    const mock = await openSettings();
    jest.spyOn(mock.api.orchestrator, "addGithubToken").mockRejectedValueOnce(new ApiError("forbidden"));
    await addToken("acme", "github_pat_a");
    expect(screen.getByRole("alert")).toHaveTextContent("Only the orchestrator's owner may change this.");
  });

  it("is translated into Polish", async () => {
    localeStore.getState().setLocale("pl");
    await openSettings();
    expect(screen.getByText("Tokeny GitHub orkiestratora")).toBeTruthy();
    expect(screen.getByLabelText("Wartość tokenu")).toBeTruthy();
  });
});
