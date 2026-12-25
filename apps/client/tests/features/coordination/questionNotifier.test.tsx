// #2989 FR-014: a new question notifies once on the desk, "All sessions" and Settings; its click opens that coordinator.
import React from "react";
import { act } from "@testing-library/react-native";
import DeskScreen from "../../../app/(app)/coordinator";
import Sessions from "../../../app/(app)/sessions";
import Settings from "../../../app/(app)/settings";
import { localeStore } from "../../../src/i18n/localeStore";
import * as notify from "../../../src/platform/notify";
import { loadPage } from "../../support/mockRouter";
import { renderWithApi } from "../../support/renderWithApi";
import { push, questionRow, withCoordinators } from "./desk/support";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1280, height: 900, scale: 1, fontScale: 1 }) }));
const mockOpened = jest.fn();
jest.mock("../../../src/features/coordination/desk/address", () => ({ ...jest.requireActual("../../../src/features/coordination/desk/address"), openCoordinator: (id: string) => mockOpened(id) }));

it.each([
  ["/coordinator", DeskScreen],
  ["/sessions", Sessions],
  ["/settings", Settings],
] as const)("notifies on %s", async (path, Screen) => {
  localeStore.getState().setLocale("en");
  jest.spyOn(notify, "pageHidden").mockReturnValue(true);
  const show = jest.spyOn(notify, "showNotification").mockImplementation(() => {});
  show.mockClear();
  const { mock, ids } = await withCoordinators("alpha", "beta");
  loadPage(path === "/coordinator" ? { id: ids.alpha! } : {}, path);
  await renderWithApi(<Screen />, mock).view;
  await act(async () => {});
  await push(mock, { type: "question", value: questionRow(ids.beta!, "q1") });
  await push(mock, { type: "question", value: questionRow(ids.beta!, "q1", { body: "more" }) });
  expect(show).toHaveBeenCalledTimes(1);
  (show.mock.calls[0]![2] as () => void)();
  expect(mockOpened).toHaveBeenLastCalledWith(ids.beta);
});
