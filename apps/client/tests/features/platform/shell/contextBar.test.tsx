// 3069 T001, T014: what the bar does with its measured widths, over a publisher of its own.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { useBarPart, type BarPart } from "../../../../src/features/platform/shell/barSlot";
import { localeStore } from "../../../../src/i18n/localeStore";
import { WithBar } from "../../../support/bar";
import { renderWithApi } from "../../../support/renderWithApi";

const mockWindow = { width: 620, height: 800, scale: 1, fontScale: 1 };
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => mockWindow }));

beforeEach(() => {
  localeStore.getState().setLocale("en");
  mockWindow.width = 620;
});

function Publisher({ part }: { part: BarPart }) {
  useBarPart("screen", part);
  return null;
}
const shown = (part: BarPart) => (
  <WithBar>
    <Publisher part={part} />
  </WithBar>
);
async function bar(part: BarPart) {
  const { view, rerender } = renderWithApi(shown(part));
  await view;
  return { publish: (next: BarPart) => act(async () => void rerender(shown(next))) };
}

type Node = { props: Record<string, unknown>; parent: Node | null };
/** The nearest node at or above `testID` that has the prop `prop`. */
function above(testID: string, prop: (props: Record<string, unknown>) => boolean): Node {
  let node = screen.getByTestId(testID) as unknown as Node | null;
  while (node && !prop(node.props)) node = node.parent;
  if (!node) throw new Error(`nothing above ${testID} matches`);
  return node;
}
/** Reports `width` as the measured width of the piece `testID` is in. */
const measure = (testID: string, width: number) => act(async () => void fireEvent(above(testID, (p) => !!p.onLayout) as never, "layout", { nativeEvent: { layout: { width, height: 30 } } }));
const press = (testID: string) => act(async () => void fireEvent.press(screen.getByTestId(testID)));

const identity = { title: "alpha", titleTestID: "name" };
const options = (working: number) => [
  { id: "all", label: "All", count: 5, testID: "f-all" },
  { id: "working", label: "Working", count: working, testID: "f-working" },
];
const filters = (working: number): BarPart => ({ identity, views: { kind: "filters", value: "all", options: options(working), onChange: () => {} } });

it("keeps the open filter menu when a count changes its wording, by the last known width", async () => {
  const { publish } = await bar(filters(2));
  await measure("name", 100);
  await measure("session-filters", 600);
  await press("session-filter");
  expect(screen.getByTestId("f-working")).toBeTruthy();
  await publish(filters(3));
  // Still the one control with its menu open, not the filters side by side again.
  expect(screen.queryByTestId("session-filters")).toBeNull();
  expect(screen.getByTestId("f-working")).toHaveTextContent("Working 3");
});

it.each([
  ["the view shown in the chat's place", "Queue", "Queue"],
  ["a worker, which is no view", undefined, "Views"],
] as const)("names the collapsed view control for %s", async (_what, elsewhere, label) => {
  const tabs: BarPart = { identity, views: { kind: "tabs", value: "", ...(elsewhere ? { elsewhere } : {}), options: [{ id: "chat", label: "Chat", testID: "tab-chat" }], onChange: () => {} } };
  await bar(tabs);
  await measure("name", 200);
  await measure("tab-chat", 600);
  expect(screen.getByTestId("bar-views")).toHaveTextContent(label);
});

it("announces the state from a node that stays when the words change", async () => {
  const state = (label: string): BarPart => ({ identity, state: { glyph: "●", tone: "muted", label, live: true, testID: "mark" } });
  const { publish } = await bar(state("Running"));
  const status = above("mark", (p) => p.role === "status");
  await publish(state("Needs your answer"));
  expect(above("mark", (p) => p.role === "status")).toBe(status);
});

it("measures the needs-you count from its mount, also without its word", async () => {
  await bar({ identity, needs: { count: 2, label: "2 need you", onPress: () => {} }, views: filters(2).views });
  await measure("name", 200);
  await measure("session-filters", 700);
  expect(screen.getByTestId("desk-needs-badge")).not.toHaveTextContent("Needs you");
  expect(screen.getByTestId("desk-needs-badge").props.onLayout).toBeDefined();
});

it("on a phone keeps the path it drops in the details panel and its links in the menu", async () => {
  mockWindow.width = 390;
  const up = jest.fn();
  const changes = jest.fn();
  await bar({
    identity: {
      title: "session",
      titleTestID: "name",
      path: [
        { label: "app", testID: "breadcrumb-project", onPress: up },
        { label: "feature-2", testID: "breadcrumb-worktree", menuLabel: "Show changes of feature-2", onPress: changes },
      ],
    },
  });
  expect(screen.queryByTestId("breadcrumb-project")).toBeNull();
  await press("bar-details");
  expect(screen.getByTestId("bar-path")).toHaveTextContent("app › feature-2");
  await press("bar-menu");
  expect(screen.getByTestId("breadcrumb-worktree")).toHaveTextContent(/Show changes of feature-2/);
  await press("breadcrumb-worktree");
  expect(changes).toHaveBeenCalled();
  await press("bar-menu");
  await press("breadcrumb-project");
  expect(up).toHaveBeenCalled();
});

it("on a phone sets the path's links, the screen's actions and the bar's own apart", async () => {
  mockWindow.width = 390;
  await bar({
    identity: { title: "session", titleTestID: "name", path: [{ label: "app", testID: "breadcrumb-project", onPress: () => {} }] },
    menu: [{ id: "end", label: "End session", onPress: () => {} }],
  });
  await press("session-menu");
  expect(screen.queryByTestId("breadcrumb-project-divider")).toBeNull();
  expect(screen.getByTestId("end-divider")).toBeTruthy();
  expect(screen.getByTestId("settings-open-divider")).toBeTruthy();
  expect(screen.queryByTestId("sign-out-divider")).toBeNull();
});
