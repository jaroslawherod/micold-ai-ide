// #3160 US1, US2: the coordinator's state area on the desk: read, edit, and a save that would replace a change
// the user did not see.
import { act, fireEvent, screen } from "@testing-library/react-native";
import { localeStore } from "../../../../src/i18n/localeStore";
import { openDesk, press, withCoordinators } from "./support";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 390, height: 844, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
});

// Each test has a coordinator of its own name: a draft outlives the screen that made it.
async function opened(name: string, path: string) {
  const { mock, ids } = await withCoordinators(name);
  const id = ids[name]!;
  mock.control.setStateFile(id, "memory.md", "what I learned");
  await openDesk(mock, { id, view: "state" });
  await press(`state-file-${path}`);
  return { mock, id };
}

const field = () => screen.getByTestId("state-file-text");
const type = (text: string) => act(async () => void fireEvent.changeText(field(), text));
const stored = async (mock: Awaited<ReturnType<typeof opened>>["mock"], id: string) => (await mock.api.orchestrator.readStateFile(id, "memory.md")).content;

it("shows a file and saves what the user writes", async () => {
  const { mock, id } = await opened("one", "memory.md");
  expect(field().props.value).toBe("what I learned");
  await type("what I learned\nand more");
  await press("state-save");
  expect(await stored(mock, id)).toBe("what I learned\nand more");
});

it("shows the ledger read-only, with no save", async () => {
  await opened("two", "ledger.md");
  expect(field().props.editable).toBe(false);
  expect(screen.queryByTestId("state-save")).toBeNull();
});

it("keeps the draft when the coordinator changed the file, and overwrites only when confirmed", async () => {
  const { mock, id } = await opened("three", "memory.md");
  await type("mine");
  mock.control.setStateFile(id, "memory.md", "the coordinator's");
  await press("state-save");
  expect(screen.getByTestId("state-conflict")).toBeTruthy();
  expect(field().props.value).toBe("mine");
  expect(await stored(mock, id)).toBe("the coordinator's");
  await press("state-conflict-overwrite");
  await press("state-conflict-confirm-confirm");
  expect(await stored(mock, id)).toBe("mine");
});

it("gives a viewer the text and nothing to change it with", async () => {
  const { mock } = await opened("four", "memory.md");
  await act(async () => mock.control.setRole("viewer"));
  expect(field().props.editable).toBe(false);
  expect(screen.queryByTestId("state-save")).toBeNull();
});

it("says why the files cannot be read", async () => {
  const { mock, ids } = await withCoordinators("five");
  mock.control.failStateFiles("area_missing");
  await openDesk(mock, { id: ids.five!, view: "state" });
  expect(screen.getByTestId("state-files-failed")).toBeTruthy();
});

it("cancels a draft, reloads after a conflict, and goes back to the list", async () => {
  const { mock, id } = await opened("six", "memory.md");
  await type("mine");
  await press("state-cancel");
  expect(field().props.value).toBe("what I learned");
  await type("mine");
  mock.control.setStateFile(id, "memory.md", "newer");
  await press("state-save");
  await press("state-conflict-reload");
  await press("state-conflict-confirm-confirm");
  expect(field().props.value).toBe("newer");
  expect(screen.queryByTestId("state-conflict")).toBeNull();
  await press("state-back");
  expect(screen.getByTestId("state-files")).toBeTruthy();
});
