// #2992 US1, US2 (FR-002, FR-003, FR-012): Settings > Coordinators offers a default model for
// coordinators and one for workers. A chip shows the value in force and no other: the feed's.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, type DefaultModels, type Snapshot } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { SettingsPage } from "../../../../src/features/platform/settings/SettingsPage";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { createSnapshotStore } from "../../../../src/features/platform/sidebar/store";
import { localeStore } from "../../../../src/i18n/localeStore";
import { expectFailed, expectLoading, holdFirst } from "../../../support/reads";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.setTimeout(20_000);

const COORDINATORS = "default-model-coordinator";
const WORKERS = "default-model-worker";

async function open(mock = createMockApi()) {
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SettingsPage section="coordinators" onSection={() => {}} onBack={() => {}} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return mock;
}

const press = (testID: string) => act(async () => void fireEvent.press(screen.getByTestId(testID)));
const label = (testID: string) => screen.getByTestId(testID).props.accessibilityLabel as string;
const disabled = (testID: string) => screen.getByTestId(testID).props.accessibilityState.disabled as boolean;
const optionsOf = (testID: string) => screen.getAllByTestId(new RegExp(`^${testID}-[^-]+$`)).map((o) => (o.props.testID as string).slice(testID.length + 1)).filter((v) => v !== "container");

beforeEach(() => localeStore.getState().setLocale("en"));

describe("the default models in Settings", () => {
  it("offers Default and the CLI's models for each, and says when a change holds", async () => {
    await open();
    expect(label(COORDINATORS)).toBe("Coordinators: Default");
    expect(label(WORKERS)).toBe("Workers: Default");
    expect(within(screen.getByTestId("settings-default-models")).getByText(/sessions started afterwards/)).toBeOnTheScreen();
    for (const chip of [COORDINATORS, WORKERS]) {
      await press(chip);
      expect(optionsOf(chip)).toEqual(["default", "sonnet", "opus", "haiku"]);
      await press(`${chip}-default`);
    }
  });

  it("sends one role per pick, Default as null, and shows what the feed brings", async () => {
    const mock = await open();
    const set = jest.spyOn(mock.api.orchestrator, "setDefaultModel");
    await press(WORKERS);
    await press(`${WORKERS}-haiku`);
    expect(set.mock.calls).toEqual([["worker", "haiku"]]);
    expect(label(WORKERS)).toBe("Workers: Haiku");
    expect(label(COORDINATORS)).toBe("Coordinators: Default");
    await press(WORKERS);
    await press(`${WORKERS}-default`);
    expect(set).toHaveBeenLastCalledWith("worker", null);
    expect(label(WORKERS)).toBe("Workers: Default");
    await act(async () => mock.control.pushChange({ kind: "default-models", defaultModels: { coordinator: "opus", worker: null } }));
    expect(label(COORDINATORS)).toBe("Coordinators: Opus");
  });

  it("keeps a stored name that is not offered in the list", async () => {
    const mock = await open();
    await act(async () => mock.control.pushChange({ kind: "default-models", defaultModels: { coordinator: "sonnet-9", worker: null } }));
    expect(label(COORDINATORS)).toBe("Coordinators: sonnet-9");
    await press(COORDINATORS);
    expect(screen.getByTestId(`${COORDINATORS}-sonnet-9`)).toBeOnTheScreen();
  });

  it.each<[string, ApiError, RegExp]>([
    ["refused", new ApiError("refused", "invalid_choice"), /not saved.*cannot be chosen/],
    ["unsent", new ApiError("unavailable"), /not saved.*not reachable/],
  ])("keeps the value in force on a %s pick and says why; the next pick clears it", async (_name, error, says) => {
    const mock = await open();
    let fail: (e: ApiError) => void = () => {};
    const set = jest.spyOn(mock.api.orchestrator, "setDefaultModel").mockImplementationOnce(() => new Promise<DefaultModels>((_, no) => (fail = no)));
    await press(COORDINATORS);
    await press(`${COORDINATORS}-opus`);
    expect([disabled(COORDINATORS), disabled(WORKERS)]).toEqual([true, true]);
    expect(label(COORDINATORS)).toBe("Coordinators: Default");
    await act(async () => fail(error));
    expect(screen.getByRole("alert")).toHaveTextContent(says);
    expect(label(COORDINATORS)).toBe("Coordinators: Default");
    expect(disabled(COORDINATORS)).toBe(false);
    await press(COORDINATORS);
    await press(`${COORDINATORS}-opus`);
    expect(set).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(label(COORDINATORS)).toBe("Coordinators: Opus");
  });

  it("offers nothing to pick until the pair was read", async () => {
    const mock = createMockApi();
    const read = mock.api.orchestrator.getSnapshot;
    jest.spyOn(mock.api.orchestrator, "getSnapshot").mockImplementation(async () => ({ ...(await read()), defaultModels: undefined }) as Snapshot);
    await open(mock);
    expect([disabled(COORDINATORS), disabled(WORKERS)]).toEqual([true, true]);
    await act(async () => mock.control.pushChange({ kind: "default-models", defaultModels: { coordinator: null, worker: "haiku" } }));
    expect([disabled(COORDINATORS), disabled(WORKERS)]).toEqual([false, false]);
    expect(label(WORKERS)).toBe("Workers: Haiku");
  });

  it("is not there for a viewer", async () => {
    const mock = createMockApi();
    mock.control.setRole("viewer");
    await open(mock);
    expect(screen.queryByTestId("settings-body-coordinators")).toBeNull();
    expect(screen.queryByTestId(COORDINATORS)).toBeNull();
  });
});

// #3109 (FR-008): the pair comes with the snapshot.
describe("before the first snapshot", () => {
  const NAME = "Global default models";

  it("asks for no second snapshot while one is being read", () => {
    const mock = createMockApi();
    const read = jest.spyOn(mock.api.orchestrator, "getSnapshot").mockImplementation(() => new Promise<Snapshot>(() => {}));
    const store = createSnapshotStore(mock.api);
    const stop = store.getState().start();
    const before = read.mock.calls.length;
    store.getState().reload();
    store.getState().reload();
    expect(read).toHaveBeenCalledTimes(before);
    stop();
  });

  it("shows an indicator in place of the chips, then the reason, then the chips", async () => {
    const mock = createMockApi();
    const read = holdFirst(mock, "getSnapshot");
    await open(mock);
    expectLoading("settings-default-models", NAME);
    expect(screen.queryByTestId(COORDINATORS)).toBeNull();
    await read.fail();
    expectFailed("settings-default-models", NAME);
    // The connection coming back asks again.
    await act(async () => mock.control.dropConnection());
    await act(async () => mock.control.restoreConnection());
    expect(screen.queryByTestId("settings-default-models-failed")).toBeNull();
    expect(screen.getByTestId(COORDINATORS)).toBeOnTheScreen();
  });

  it("asks for the snapshot again on Retry while the connection stays up, one request at a time", async () => {
    const mock = createMockApi();
    const first = holdFirst(mock, "getSnapshot");
    await open(mock);
    await first.fail();
    const second = holdFirst(mock, "getSnapshot");
    const asked = second.calls();
    const retry = () => act(async () => fireEvent.press(screen.getByRole("button", { name: `Retry loading ${NAME}` })));
    await retry();
    expect(second.calls()).toBe(asked + 1);
    expectLoading("settings-default-models", NAME);
    await second.fail();
    expectFailed("settings-default-models", NAME);
    await retry();
    expect(screen.queryByTestId("settings-default-models-failed")).toBeNull();
    expect(screen.getByTestId(COORDINATORS)).toBeOnTheScreen();
  });

  it("keeps the reason without its Retry once the app has stopped trying to connect", async () => {
    const mock = createMockApi();
    const first = holdFirst(mock, "getSnapshot");
    await open(mock);
    await first.fail();
    const retry = { name: `Retry loading ${NAME}` };
    expect(screen.getByRole("button", retry)).toBeOnTheScreen();
    await act(async () => mock.control.goOffline());
    expectFailed("settings-default-models", NAME);
    expect(screen.queryByRole("button", retry)).toBeNull();
  });

  it("shows no indicator once the app has stopped trying to connect", async () => {
    const mock = createMockApi();
    holdFirst(mock, "getSnapshot");
    await open(mock);
    await act(async () => mock.control.goOffline());
    expect(screen.queryByRole("progressbar")).toBeNull();
  });
});
