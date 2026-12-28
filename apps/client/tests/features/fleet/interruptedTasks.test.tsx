// #2126 M9 T069 (US7, FR-023): a task a restart of its daemon interrupted is listed on the
// daemon's settings with a Restart button; pressing it sends the order again and the row goes.
// A stateless daemon keeps no sessions, so the row says to start them again. English and Polish.
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { daemonId } from "@micold/protocol";
import { localeStore } from "../../../src/i18n/localeStore";
import en from "../../../src/i18n/en.json";
import pl from "../../../src/i18n/pl.json";
import { checkRead } from "../../support/reads";
import { openSettings } from "../../support/settings";

jest.setTimeout(20_000);

const d1 = daemonId("d1");
const KEYS = ["settings.interrupted.title", "settings.interrupted.explain", "settings.interrupted.row", "settings.interrupted.restart", "settings.interrupted.restarted"];
const task = { daemon: d1, task: "location:d1:p#w1", project: "d1:p", dir: "w1" };

describe("interrupted tasks (#2126 M9)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("lists an interrupted task and restarts it", async () => {
    const mock = createMockApi();
    mock.control.setInterruptedTasks([task]);
    const restart = jest.spyOn(mock.api.orchestrator, "restartTask");
    await openSettings(mock);
    const section = within(screen.getByTestId("settings-interrupted-d1"));
    expect(section.getByText("d1:p — w1")).toBeTruthy();
    await act(async () => fireEvent.press(section.getByRole("button", { name: en["settings.interrupted.restart"] })));
    expect(restart).toHaveBeenCalledWith(d1, task.task);
    expect(screen.queryByRole("button", { name: en["settings.interrupted.restart"] })).toBeNull();
    expect(screen.getByText(en["settings.interrupted.restarted"])).toBeTruthy();
  });

  it("shows nothing when no task was interrupted", async () => {
    await openSettings(createMockApi());
    expect(screen.queryByTestId("settings-interrupted-d1")).toBeNull();
  });

  it("has every string in English and Polish", () => {
    for (const key of KEYS) {
      expect(en).toHaveProperty([key]);
      expect(pl).toHaveProperty([key]);
    }
  });
});

// #3109 (FR-007, FR-008).
it("shows an indicator while they are read, why they could not be, and asks again when Tokens is opened again", async () => {
  localeStore.getState().setLocale("en");
  const mock = createMockApi();
  mock.control.setInterruptedTasks([task]);
  await checkRead({ mock, section: "tokens", method: "listInterruptedTasks", note: "settings-interrupted-d1", name: en["settings.interrupted.title"], ready: () => screen.queryByText("d1:p — w1") });
});

it("keeps both rows gone when two restarts end together", async () => {
  localeStore.getState().setLocale("en");
  const mock = createMockApi();
  mock.control.setInterruptedTasks([task, { ...task, task: "location:d1:p#w2", dir: "w2" }]);
  const ends: (() => void)[] = [];
  jest.spyOn(mock.api.orchestrator, "restartTask").mockImplementation(() => new Promise<never>((resolve) => ends.push(() => (resolve as () => void)())));
  await openSettings(mock);
  for (const button of screen.getAllByRole("button", { name: en["settings.interrupted.restart"] })) await act(async () => fireEvent.press(button));
  expect(ends).toHaveLength(2);
  await act(async () => ends.forEach((end) => end()));
  expect(screen.queryByRole("button", { name: en["settings.interrupted.restart"] })).toBeNull();
});
