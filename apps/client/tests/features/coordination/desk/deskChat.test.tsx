// #2989 FR-007, FR-009: the desk's chat is the coordinator's own session; its questions are not above it.
import { act, screen } from "@testing-library/react-native";
import en from "../../../../src/i18n/en.json";
import { localeStore } from "../../../../src/i18n/localeStore";
import { openDesk, run, withCoordinators } from "./support";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1440, height: 900, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  window.localStorage.clear();
  localeStore.getState().setLocale("en");
});

async function chat(attempts = 0) {
  const { mock, ids } = await withCoordinators("alpha");
  await openDesk(mock, { id: ids.alpha! });
  await run(mock, ids.alpha!, 0, attempts);
  return { mock, id: ids.alpha! };
}

it("shows the session with its composer, and no recovery line at the first start", async () => {
  await chat();
  expect(await screen.findByTestId("transcript-view")).toBeTruthy();
  expect(screen.getByLabelText("Prompt")).toBeTruthy();
  expect(screen.queryByTestId("coordinator-recovered")).toBeNull();
  expect(screen.queryByTestId("coordinator-composer-disabled")).toBeNull();
});

it("says that a recovered session does not restore the earlier conversation", async () => {
  await chat(1);
  expect(screen.getByTestId("coordinator-recovered")).toHaveTextContent(en["coordinator.page.recovered"]);
});

it("shows no question above the chat", async () => {
  const { mock, id } = await chat();
  await act(async () =>
    mock.control.pushChange({
      kind: "upsert",
      entity: { type: "question", value: { request_id: "q1", coordinator: id, asker_session: "w1", subject: "Go on?", body: "", options: ["Go on"], user_only: true, created_at: 1, escalated: true, status: "pending" } },
    }),
  );
  expect(screen.queryByTestId("chat-questions")).toBeNull();
});
