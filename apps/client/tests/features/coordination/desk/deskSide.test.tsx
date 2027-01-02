// 3069 M2 review (A1, A3): what a hidden right column leaves behind, and what it must not lose.
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError } from "@micold/protocol";
import en from "../../../../src/i18n/en.json";
import { localeStore } from "../../../../src/i18n/localeStore";
import { resetDrafts } from "../../../../src/platform/drafts";
import { preferences } from "../../../../src/platform/preferences";
import { childRow, openDesk, press, push, questionRow, run, withCoordinators } from "./support";

const { routerCalls } = require("../../../support/mockRouter");

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1440, height: 900, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
  preferences.setState({ sideHidden: false, wideSideShown: false });
  resetDrafts();
});

async function desk(params: Record<string, string> = {}) {
  const { mock, ids } = await withCoordinators("alpha");
  const id = ids.alpha!;
  await openDesk(mock, { id, ...params });
  return { mock, id };
}
const view = () => screen.queryByTestId("desk-view");

it("showing the column closes the view it takes over from, so hiding it again is the chat", async () => {
  preferences.setState({ sideHidden: true });
  await desk();
  await press("desk-menu");
  await press("desk-open-needs");
  expect(view()).toBeTruthy();
  await press("desk-side-toggle");
  await press("desk-side-toggle");
  expect(screen.queryByTestId("desk-side")).toBeNull();
  expect(view()).toBeNull();
});

it("a tab leaves a view that the address names and the column shows instead", async () => {
  await desk({ view: "needs" });
  expect(view()).toBeNull();
  await press("coordinator-tab-chat");
  await press("desk-side-toggle");
  expect(view()).toBeNull();
});

it("showing the column drops a view under an open worker, and keeps the worker", async () => {
  preferences.setState({ sideHidden: true });
  const { mock, id } = await desk({ view: "needs" });
  await push(mock, { type: "child", value: childRow(id, "u1") });
  // A worker opened over the view, so there is an entry behind it, as after a reload's Back and Forward.
  await act(async () => routerCalls.push({ pathname: "/coordinator", params: { id, view: "needs", worker: "u1" } }));
  expect(screen.getByTestId("child-transcript")).toBeTruthy();
  await press("desk-side-toggle");
  expect(screen.getByTestId("child-transcript")).toBeTruthy();
  expect(routerCalls.back).not.toHaveBeenCalled();
});

it.each([
  ["the column hidden and shown", ["desk-side-toggle", "desk-side-toggle"]],
  ["the Board opened and left", ["coordinator-tab-kanban", "coordinator-tab-chat"]],
])("keeps an answered card and its refusal over %s", async (_name, steps) => {
  const { mock, id } = await desk();
  await run(mock, id);
  await push(mock, { type: "question", value: questionRow(id, "q1", { options: ["main"] }) });
  jest.spyOn(mock.api.orchestrator, "answerQuestion").mockImplementationOnce(async () => {
    mock.control.pushBatch([{ kind: "upsert", entity: { type: "question", value: questionRow(id, "q1", { options: ["main"], status: "answered", answered_by: { kind: "user", name: "Ola" }, answer: "next" }) } }]);
    throw new ApiError("refused", "already_answered");
  });
  await act(async () => void fireEvent.press(screen.getByLabelText("Answer main")));
  for (const step of steps) await press(step);
  expect(screen.getByTestId("question-failure-q1")).toHaveTextContent(en["refusal.question.alreadyAnswered"]);
  expect(screen.getByTestId("question-answered-q1")).toHaveTextContent(/Ola.*next/);
  await press("question-seen-q1");
  expect(screen.queryByTestId("question-q1")).toBeNull();
});
