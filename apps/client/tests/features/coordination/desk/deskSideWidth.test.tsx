// The desk's right column is resizable by its start edge: the width is remembered, capped so that the
// chat keeps its least width, reset on request, and absent where there is no column.
import { act, fireEvent, screen } from "@testing-library/react-native";
import { localeStore } from "../../../../src/i18n/localeStore";
import { resetDrafts } from "../../../../src/platform/drafts";
import { preferences, SIDE_WIDTH_KEY } from "../../../../src/platform/preferences";
import { openDesk, press, withCoordinators } from "./support";

const mockWindow = { width: 1440, height: 900, scale: 1, fontScale: 1 };
jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => mockWindow }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
  preferences.setState({ sideHidden: false, sideWidth: 340, drawerCollapsed: false, drawerWidth: 300 });
  resetDrafts();
});

async function desk(width = 1440) {
  mockWindow.width = width;
  const { mock, ids } = await withCoordinators("alpha");
  await openDesk(mock, { id: ids.alpha! });
}
const handle = () => screen.getByTestId("desk-side-resize");
const column = () => screen.getByTestId("desk-side-column");
const key = (k: string) => act(async () => fireEvent(handle(), "keyDown", { key: k, preventDefault: () => {} }));

it("widens by the keyboard and remembers the width", async () => {
  await desk();
  expect(column()).toHaveStyle({ width: 340 });
  await key("ArrowLeft");
  expect(column()).toHaveStyle({ width: 356 });
  expect(window.localStorage.getItem(SIDE_WIDTH_KEY)).toBe("356");
  await key("End");
  expect(column()).toHaveStyle({ width: 720 });
  await key("Home");
  expect(column()).toHaveStyle({ width: 280 });
});

it("shows no more than leaves the chat its width, and keeps the remembered one", async () => {
  preferences.setState({ sideWidth: 720 });
  await desk(1100); // A pane of 800.
  expect(column()).toHaveStyle({ width: 440 });
  expect(handle().props["aria-valuemax"]).toBe(440);
  await key("End");
  expect(preferences.getState().sideWidth).toBe(720);
});

it("resets on Enter, and from the menu while the width is not the default", async () => {
  await desk();
  await press("desk-menu");
  expect(screen.queryByTestId("desk-side-reset")).toBeNull();
  await press("desk-menu");
  await key("End");
  await key("Enter");
  expect(column()).toHaveStyle({ width: 340 });
  await key("End");
  await press("desk-menu");
  await press("desk-side-reset");
  expect(column()).toHaveStyle({ width: 340 });
});

it.each([390, 900])("has no handle at %i, where there is no column", async (width) => {
  await desk(width);
  expect(screen.queryByTestId("desk-side-resize")).toBeNull();
});
