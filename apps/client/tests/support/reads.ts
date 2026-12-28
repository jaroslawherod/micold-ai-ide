// A read of a Settings section held back, failed and asked again, as its place shows it (#3109, FR-007, FR-008).
import { act, screen, within } from "@testing-library/react-native";
import { ApiError, type OrchestratorApi } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import type { SettingsSectionId } from "../../src/features/platform/settings/SettingsPage";
import { openPanels } from "./settings";

/** Holds back the first call of `method`; `answer` gives the mock's own answer, `fail` a refusal. Later calls are answered at once. */
export function holdFirst(mock: ReturnType<typeof createMockApi>, method: keyof OrchestratorApi) {
  const api = mock.api.orchestrator as unknown as Record<string, (...args: unknown[]) => Promise<unknown>>;
  const real = api[method]!.bind(api);
  let settle!: { answer(): void; fail(): void };
  const spy = jest.spyOn(api, method).mockImplementationOnce(
    (...args) => new Promise((resolve, reject) => (settle = { answer: () => void real(...args).then(resolve, reject), fail: () => reject(new ApiError("timeout")) })),
  );
  return { calls: () => spy.mock.calls.length, answer: () => act(async () => settle.answer()), fail: () => act(async () => settle.fail()) };
}

/** Expects the indicator named after `name` at `note`, and no reason. */
export function expectLoading(note: string, name: string) {
  expect(screen.getByTestId(`${note}-loading`)).toBe(screen.getByRole("progressbar", { name: `Loading ${name}…` }));
  expect(screen.queryByTestId(`${note}-failed`)).toBeNull();
}

export function expectFailed(note: string, name: string) {
  expect(screen.queryByTestId(`${note}-loading`)).toBeNull();
  expect(screen.getByTestId(`${note}-failed`)).toHaveTextContent(new RegExp(`${name} unavailable: .+`));
}

/**
 * The life of one read of `section`: its indicator while it is held, with no second request on a return; the
 * reason in its place; asked again when the tab is opened again, and then what it is for, which `ready` finds.
 */
export async function checkRead({ section, method, note, name, ready, mock = createMockApi() }: { section: SettingsSectionId; method: keyof OrchestratorApi; note: string; name: string; ready(): unknown; mock?: ReturnType<typeof createMockApi> }) {
  const read = holdFirst(mock, method);
  const { show } = await openPanels(section, mock);
  const asked = read.calls();
  const reopen = async () => {
    await show("account");
    await show(section);
  };
  expectLoading(note, name);
  expect(ready()).toBeNull();
  await reopen();
  expect(read.calls()).toBe(asked);
  expectLoading(note, name);
  await read.fail();
  expectFailed(note, name);
  // Opening the tab again asks again, so it offers nothing else (FR-007).
  expect(within(screen.getByTestId(`${note}-failed`)).queryByRole("button")).toBeNull();
  expect(ready()).toBeNull();
  await reopen();
  expect(read.calls()).toBe(asked + 1);
  expect(screen.queryByTestId(`${note}-loading`)).toBeNull();
  expect(screen.queryByTestId(`${note}-failed`)).toBeNull();
  expect(ready()).not.toBeNull();
}
