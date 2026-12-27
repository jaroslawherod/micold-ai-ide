// #2098 T020: the changed-file list renders status, counts and marks, and is keyboard operable.
import React from "react";
import { fireEvent, render, screen } from "@testing-library/react-native";
import { PaperProvider } from "react-native-paper";
import type { ChangedFile } from "@micold/protocol";
import { ChangedFileList } from "../../../src/features/review/ChangedFileList";
import { IntlProvider } from "../../../src/i18n/IntlProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { buildTheme } from "../../../src/theme/buildTheme";

const f = (over: Partial<ChangedFile> & { path: string }): ChangedFile => ({ status: "modified", untracked: false, added: 1, removed: 2, binary: false, large: false, ...over });
const FILES = [
  f({ path: "a.ts" }),
  f({ path: "b.md", status: "added", untracked: true, added: 5, removed: 0 }),
  f({ path: "new.ts", from: "old.ts", status: "renamed" }),
  f({ path: "logo.png", binary: true, added: 0, removed: 0 }),
  f({ path: "big.json", large: true }),
];

async function list(onSelect = jest.fn(), selected?: string, omitted?: number) {
  await render(
    <PaperProvider theme={buildTheme("light")}>
      <IntlProvider>
        <ChangedFileList files={FILES} selected={selected} onSelect={onSelect} omitted={omitted} />
      </IntlProvider>
    </PaperProvider>,
  );
  return onSelect;
}

describe("ChangedFileList (#2098)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows status, counts, untracked, rename and binary or large marks", async () => {
    await list();
    expect(screen.getAllByTestId("changed-file")).toHaveLength(5);
    expect(screen.getAllByTestId("changed-file-counts")[0]).toHaveTextContent("+1 -2");
    expect(screen.getAllByTestId("changed-file-status")[1]).toHaveTextContent("added");
    const marks = screen.getAllByTestId("changed-file-mark").map((m) => m.props.children);
    expect(marks).toEqual(["untracked", "binary", "large"]);
    expect(screen.getByText("old.ts → new.ts")).toBeTruthy();
  });

  it("marks the selected row and picks a row by press", async () => {
    const onSelect = await list(jest.fn(), "b.md");
    expect(screen.getAllByTestId("changed-file")[1]!.props.accessibilityState.selected).toBe(true);
    await fireEvent.press(screen.getAllByTestId("changed-file")[3]!);
    expect(onSelect).toHaveBeenCalledWith(FILES[3]);
  });

  it("picks the focused row with Enter or Space", async () => {
    const onSelect = await list();
    await fireEvent(screen.getAllByTestId("changed-file")[2]!, "keyDown", { nativeEvent: { key: "Enter" }, preventDefault: jest.fn() });
    await fireEvent(screen.getAllByTestId("changed-file")[1]!, "keyDown", { nativeEvent: { key: " " }, preventDefault: jest.fn() });
    expect(onSelect).toHaveBeenNthCalledWith(1, FILES[2]);
    expect(onSelect).toHaveBeenNthCalledWith(2, FILES[1]);
  });

  it("moves the selection with the arrow keys, within the list", async () => {
    const onSelect = await list(jest.fn(), "a.ts");
    const key = (k: string) => fireEvent(screen.getByTestId("changed-file-list"), "keyDown", { nativeEvent: { key: k }, preventDefault: jest.fn() });
    await key("ArrowDown");
    expect(onSelect).toHaveBeenLastCalledWith(FILES[1]);
    await key("ArrowUp");
    expect(onSelect).toHaveBeenCalledTimes(1); // already first: stays
    await key("x");
    expect(onSelect).toHaveBeenCalledTimes(1);
  });

  it("starts at the first or the last row when nothing is selected", async () => {
    const onSelect = await list();
    await fireEvent(screen.getByTestId("changed-file-list"), "keyDown", { nativeEvent: { key: "ArrowUp" } });
    expect(onSelect).toHaveBeenLastCalledWith(FILES[4]);
    await fireEvent(screen.getByTestId("changed-file-list"), "keyDown", { nativeEvent: { key: "ArrowDown" } });
    expect(onSelect).toHaveBeenLastCalledWith(FILES[0]);
  });

  it("has one tab stop and is a listbox of options", async () => {
    await list(jest.fn(), "b.md");
    expect(screen.getByTestId("changed-file-list").props.role).toBe("listbox");
    const rows = screen.getAllByTestId("changed-file");
    expect(rows.map((r) => r.props.tabIndex)).toEqual([-1, 0, -1, -1, -1]);
    expect(rows[0]!.props.role).toBe("option");
  });

  it("notes the files that are not listed", async () => {
    await list(jest.fn(), undefined, 7);
    expect(screen.getByTestId("changed-file-omitted")).toHaveTextContent("7 more changed files are not listed.");
  });
});
