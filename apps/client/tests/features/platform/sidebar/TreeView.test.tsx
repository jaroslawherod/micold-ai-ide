// TreeView (2174 FR-019, US6 scenario 2): tree roles, one roving tab stop and the tree keys.
import React, { useState } from "react";
import { StyleSheet, Text } from "react-native";
import {
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react-native";
import { TreeView, type TreeItem } from "../../../../src/features/platform/sidebar/TreeView";
import { shape } from "../../../../src/theme/tokens.generated";

interface Node {
  key: string;
  children?: Node[];
}
const NODES: Node[] = [
  {
    key: "a",
    children: [{ key: "a1" }, { key: "a2", children: [{ key: "a2x" }] }],
  },
  { key: "b", children: [{ key: "b1" }] },
];

function flatten(
  nodes: Node[],
  open: Set<string>,
  level = 1,
  parentKey?: string,
): TreeItem[] {
  return nodes.flatMap((n, i) => {
    const expandable = !!n.children?.length;
    const expanded = expandable && open.has(n.key);
    const item: TreeItem = {
      key: n.key,
      level,
      parentKey,
      setSize: nodes.length,
      posInSet: i + 1,
      expandable,
      expanded,
    };
    return [
      item,
      ...(expanded ? flatten(n.children!, open, level + 1, n.key) : []),
    ];
  });
}

function Harness({
  initial = ["a"],
  rtl = false,
  onActivate = jest.fn(),
  nodes = NODES,
}: {
  initial?: string[];
  rtl?: boolean;
  onActivate?: (i: TreeItem) => void;
  nodes?: Node[];
}) {
  const [open, setOpen] = useState(new Set(initial));
  return (
    <TreeView
      label="Tree"
      testID="tree"
      rtl={rtl}
      items={flatten(nodes, open)}
      onExpand={(key, on) =>
        setOpen((s) => {
          const next = new Set(s);
          if (on) next.add(key);
          else next.delete(key);
          return next;
        })
      }
      onActivate={onActivate}
      renderItem={(i) => <Text testID="label">{i.key}</Text>}
    />
  );
}

const rows = () => screen.getAllByTestId("tree-item");
const keyOf = (el: { props: Record<string, unknown> }) =>
  screen.getAllByTestId("tree-item").indexOf(el as never);
const stop = () => rows().filter((r) => r.props.tabIndex === 0);
const press = (key: string, at = stop()[0]!) =>
  fireEvent(at, "keyDown", { nativeEvent: { key }, preventDefault: jest.fn() });
const texts = () =>
  rows().map((r) => within(r).getByTestId("label").props.children as string);

// React Native folds aria-expanded into accessibilityState.
const expandedOf = (el: { props: Record<string, unknown> }) =>
  (el.props["aria-expanded"] ??
    (el.props.accessibilityState as { expanded?: boolean } | undefined)
      ?.expanded) as boolean | undefined;

describe("TreeView", () => {
  it("draws rows from tokens: 30 px high, small radius, and a guide line under the top level", async () => {
    await render(<Harness />);
    const [a, a1] = rows();
    expect(StyleSheet.flatten(a!.props.style)).toMatchObject({ minHeight: 30, borderRadius: shape.small });
    expect(within(a!).queryByTestId("tree-guide")).toBeNull();
    expect(within(a1!).getByTestId("tree-guide")).toBeTruthy();
  });

  it("has tree roles with level, expansion, set size and position", async () => {
    await render(<Harness />);
    expect(screen.getByTestId("tree").props.role).toBe("tree");
    const [a, a1] = rows();
    expect(a!.props).toMatchObject({
      role: "treeitem",
      "aria-level": 1,
      "aria-setsize": 2,
      "aria-posinset": 1,
    });
    expect(expandedOf(a!)).toBe(true);
    expect(a1!.props).toMatchObject({
      "aria-level": 2,
      "aria-setsize": 2,
      "aria-posinset": 1,
    });
    expect(expandedOf(a1!)).toBeUndefined();
  });

  it("has exactly one tab stop, which moves with Up, Down, Home and End", async () => {
    await render(<Harness />);
    expect(stop()).toHaveLength(1);
    expect(keyOf(stop()[0]!)).toBe(0);
    await press("ArrowDown");
    await press("ArrowDown");
    expect(texts()[keyOf(stop()[0]!)]).toBe("a2");
    await press("ArrowUp");
    expect(texts()[keyOf(stop()[0]!)]).toBe("a1");
    await press("End");
    expect(texts()[keyOf(stop()[0]!)]).toBe("b");
    await press("Home");
    expect(texts()[keyOf(stop()[0]!)]).toBe("a");
    expect(stop()).toHaveLength(1);
  });

  it("Right opens a row, then moves to its first child; Left closes it, then moves to the parent", async () => {
    await render(<Harness initial={[]} />);
    expect(texts()).toEqual(["a", "b"]);
    await press("ArrowRight");
    expect(texts()).toEqual(["a", "a1", "a2", "b"]);
    await press("ArrowRight");
    expect(texts()[keyOf(stop()[0]!)]).toBe("a1");
    await press("ArrowLeft");
    expect(texts()[keyOf(stop()[0]!)]).toBe("a");
    await press("ArrowLeft");
    expect(texts()).toEqual(["a", "b"]);
  });

  it("mirrors Left and Right under a right-to-left locale", async () => {
    await render(<Harness initial={[]} rtl />);
    await press("ArrowLeft");
    expect(texts()).toEqual(["a", "a1", "a2", "b"]);
    await press("ArrowRight");
    expect(texts()).toEqual(["a", "b"]);
  });

  it("Enter activates the focused row", async () => {
    const onActivate = jest.fn();
    await render(<Harness onActivate={onActivate} />);
    await press("ArrowDown");
    await press("Enter");
    expect(onActivate).toHaveBeenCalledWith(
      expect.objectContaining({ key: "a1" }),
    );
  });

  it("keeps the tab stop on the same key when rows move, and gives it to the parent when its row goes", async () => {
    const { rerender } = await render(<Harness initial={["a", "a2"]} />);
    await press("End");
    await press("ArrowUp");
    expect(texts()[keyOf(stop()[0]!)]).toBe("a2x");
    // A new first row moves every row down: the stop stays on a2x.
    await rerender(
      <Harness initial={["a", "a2"]} nodes={[{ key: "z" }, ...NODES]} />,
    );
    expect(texts()[keyOf(stop()[0]!)]).toBe("a2x");
    // a2x is removed: its parent takes the stop.
    await rerender(
      <Harness
        initial={["a", "a2"]}
        nodes={[
          { key: "z" },
          { key: "a", children: [{ key: "a1" }, { key: "a2" }] },
          NODES[1]!,
        ]}
      />,
    );
    expect(texts()[keyOf(stop()[0]!)]).toBe("a2");
    expect(stop()).toHaveLength(1);
  });
});
