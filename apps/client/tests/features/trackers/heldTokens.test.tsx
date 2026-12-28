// #2126 M6 (FR-013, FR-017, SC-007, US5): a daemon that takes the orchestrator's tokens shows what it
// holds now (name, project, task, never a value) in place of its own token block; an older daemon
// keeps the block and says per-project tokens need a newer daemon.
import { screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { daemonId } from "@micold/protocol";
import { localeStore } from "../../../src/i18n/localeStore";
import en from "../../../src/i18n/en.json";
import pl from "../../../src/i18n/pl.json";
import { checkRead } from "../../support/reads";
import { openSettings } from "../../support/settings";

jest.setTimeout(20_000);

const d1 = daemonId("d1");
const KEYS = ["settings.heldTokens.title", "settings.heldTokens.moved", "settings.heldTokens.empty", "settings.heldTokens.row", "settings.heldTokens.needsNewer"];

describe("held tokens (#2126 M6)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("lists each held token by name, project and task in place of the daemon's own token", async () => {
    const mock = createMockApi();
    mock.control.setHeldTokens(d1, [{ name: "org", project: "github.com/o/r", task: "location:d1:p#" }]);
    await openSettings(mock);
    const section = within(screen.getByTestId("settings-held-tokens-d1"));
    expect(section.getByText("org — github.com/o/r — location:d1:p#")).toBeTruthy();
    expect(section.getByText(en["settings.heldTokens.moved"])).toBeTruthy();
    expect(screen.queryByTestId("settings-github-tokens-d1")).toBeNull();
  });

  it("says when the daemon holds no token", async () => {
    const mock = createMockApi();
    mock.control.setHeldTokens(d1, []);
    await openSettings(mock);
    expect(within(screen.getByTestId("settings-held-tokens-d1")).getByText(en["settings.heldTokens.empty"])).toBeTruthy();
  });

  it("keeps an older daemon's own token and says per-project tokens need a newer daemon", async () => {
    await openSettings(createMockApi());
    expect(screen.getByTestId("settings-github-tokens-d1")).toBeTruthy();
    expect(within(screen.getByTestId("settings-tokens-d1")).getByText(en["settings.heldTokens.needsNewer"])).toBeTruthy();
    expect(screen.queryByTestId("settings-held-tokens-d1")).toBeNull();
  });

  it("has every string in English and Polish", () => {
    for (const key of KEYS) {
      expect(en).toHaveProperty([key]);
      expect(pl).toHaveProperty([key]);
    }
  });
});

// #3109 (FR-007, FR-008).
it("shows an indicator while they are read; an answer that did not come is no word that the daemon keeps its own", async () => {
  localeStore.getState().setLocale("en");
  const mock = createMockApi();
  mock.control.setHeldTokens(d1, []);
  await checkRead({
    mock,
    section: "tokens",
    method: "getHeldTokens",
    note: "settings-held-tokens-d1",
    name: en["settings.heldTokens.title"],
    ready: () => screen.queryByTestId("settings-held-tokens-d1") ?? screen.queryByTestId("settings-github-tokens-d1"),
  });
  expect(screen.getByTestId("settings-held-tokens-d1")).toBeTruthy();
});
