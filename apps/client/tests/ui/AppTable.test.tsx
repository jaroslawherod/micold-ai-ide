// 3069 US9 (FR-209): the kit's table. Rows and cells with their roles under a header row; under
// `BREAKPOINT` of its own width the rows stack, and a column that asks for it names its value.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { AppTable, AppText } from "../../src/ui";
import { renderWithApi } from "../support/renderWithApi";

const columns = [
  { id: "task", label: "Task", flex: 3 },
  { id: "time", label: "Last activity", flex: 1, named: true },
];
const rows = [
  { key: "a", testID: "row-a", cells: [<AppText key="t">Fix it</AppText>, <AppText key="l">10:00</AppText>] },
  { key: "b", testID: "row-b", dimmed: true, cells: [<AppText key="t">Old one</AppText>, <AppText key="l">09:00</AppText>] },
];

async function show() {
  await renderWithApi(<AppTable testID="t" label="Workers" columns={columns} rows={rows} />).view;
}
const measure = (width: number) => act(async () => void fireEvent(screen.getByTestId("t"), "layout", { nativeEvent: { layout: { x: 0, y: 0, width, height: 100 } } }));

it("has a header row and a cell per column in each row", async () => {
  await show();
  await measure(1200);
  expect(screen.getByTestId("t").props).toMatchObject({ role: "table", accessibilityLabel: "Workers" });
  for (const c of ["task", "time"]) expect(screen.getByTestId(`t-head-${c}`).props.role).toBe("columnheader");
  expect(screen.getByTestId("t-head-time")).toHaveTextContent("Last activity");
  const row = screen.getByTestId("row-a");
  expect(row.props.role).toBe("row");
  for (const c of ["task", "time"]) expect(screen.getByTestId(`t-cell-a-${c}`).props.role).toBe("cell");
  // Columns share the width as they ask; a greyed row stays greyed.
  expect(StyleSheet.flatten(screen.getByTestId("t-head-task").props.style).flexGrow).toBe(3);
  expect(StyleSheet.flatten(screen.getByTestId("row-b").props.style).opacity).toBe(0.6);
});

it("stacks its rows where it is narrow, naming the values that ask for it", async () => {
  await show();
  await measure(390);
  expect(screen.getByTestId("t").props.role).toBe("list");
  expect(screen.queryByTestId("t-head-task")).toBeNull();
  const row = screen.getByTestId("row-a");
  expect(row.props.role).toBe("listitem");
  expect(within(row).getByText("Last activity")).toBeTruthy();
  expect(within(row).queryByText("Task")).toBeNull();
  expect(within(row).getByText("10:00")).toBeTruthy();
});

it("stacks under the width its caller sets", async () => {
  await renderWithApi(<AppTable testID="t" label="Workers" columns={columns} rows={rows} stackBelow={800} />).view;
  await measure(700);
  expect(screen.getByTestId("t").props.role).toBe("list");
});

it("leaves out a stacked value that is not there, and its name", async () => {
  await renderWithApi(<AppTable testID="t" label="Workers" columns={columns} rows={[{ key: "c", testID: "row-c", cells: [<AppText key="t">Fix it</AppText>, null] }]} />).view;
  await measure(390);
  const row = screen.getByTestId("row-c");
  expect(within(row).queryByText("Last activity")).toBeNull();
  expect(row.children).toHaveLength(1);
});
