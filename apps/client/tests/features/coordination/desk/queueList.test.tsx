// #2989 US2 s6, FR-011: the tasks still to be taken, in their order, with their marks.
import { screen, within } from "@testing-library/react-native";
import en from "../../../../src/i18n/en.json";
import { localeStore } from "../../../../src/i18n/localeStore";
import { openDesk, push, taskRow, withCoordinators } from "./support";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1440, height: 900, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  window.localStorage.clear();
  localeStore.getState().setLocale("en");
});

it("numbers the queued tasks, marks them, and says when there is none", async () => {
  const { mock, ids } = await withCoordinators("alpha");
  const id = ids.alpha!;
  await openDesk(mock, { id, view: "queue" });
  const section = () => within(screen.getByTestId("desk-queue"));
  expect(section().getByTestId("desk-queue-empty")).toHaveTextContent(en["desk.queue.empty"]);
  await push(
    mock,
    { type: "task", value: taskRow(id, "t1", { position: 1, blocks: [{ cause: "bounce_limit" }] as never }) },
    { type: "task", value: taskRow(id, "t2", { position: 2, hold: { by: { kind: "coordinator" } } as never }) },
    { type: "task", value: taskRow(id, "t3", { position: 3, first: { place: 1 } as never }) },
    { type: "task", value: taskRow(id, "t4", { phase: "implement" }) },
  );
  const rows = section().getAllByTestId(/^desk-queue-t\d$/);
  expect(rows.map((r) => r.props.testID)).toEqual(["desk-queue-t3", "desk-queue-t1", "desk-queue-t2"]);
  expect(rows[0]).toHaveTextContent(/1\..*task t3.*First/);
  expect(rows[1]).toHaveTextContent(/2\..*task t1.*Blocked/);
  expect(rows[2]).toHaveTextContent(/3\..*task t2.*On hold/);
});

it("cuts a long title and gives its full text", async () => {
  const { mock, ids } = await withCoordinators("alpha");
  await openDesk(mock, { id: ids.alpha!, view: "queue" });
  const title = "A very long task title ".repeat(12).trim();
  await push(mock, { type: "task", value: taskRow(ids.alpha!, "t1", { title }) });
  expect(within(screen.getByTestId("desk-queue")).getByText(title).props.numberOfLines).toBe(1);
});
