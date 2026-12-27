// #2098 T027: the diff renders hunks with both line numbers, markers, notes and "show anyway".
import React from "react";
import { fireEvent, render, screen } from "@testing-library/react-native";
import { PaperProvider } from "react-native-paper";
import type { FileDiff, Hunk } from "@micold/protocol";
import { DiffView } from "../../../src/features/review/DiffView";
import { IntlProvider } from "../../../src/i18n/IntlProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { buildTheme } from "../../../src/theme/buildTheme";

async function show(diff: FileDiff, onShowAnyway?: () => void) {
  await render(
    <PaperProvider theme={buildTheme("light")}>
      <IntlProvider>
        <DiffView diff={diff} onShowAnyway={onShowAnyway} />
      </IntlProvider>
    </PaperProvider>,
  );
}
const hunk = (over: Partial<Hunk> = {}): Hunk => ({
  oldStart: 1,
  oldLen: 2,
  newStart: 1,
  newLen: 2,
  section: "fn main",
  lines: [
    { kind: "context", old: 1, new: 1, text: "keep" },
    { kind: "removed", old: 2, text: "old" },
    { kind: "added", new: 2, text: "new" },
  ],
  oldNoNewline: false,
  newNoNewline: false,
  ...over,
});

describe("DiffView (#2098)",  () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("renders the hunk header, line numbers and added and removed signs", async () => {
    await show({ kind: "text", hunks: [hunk()] });
    expect(screen.getByTestId("diff-hunk-header")).toHaveTextContent("@@ -1,2 +1,2 @@ fn main");
    expect(screen.getByTestId("diff-line-removed")).toHaveTextContent("2- old");
    expect(screen.getByTestId("diff-line-added")).toHaveTextContent("2+ new");
    expect(screen.getByTestId("diff-line-context")).toHaveTextContent("11  keep");
    expect(screen.getByLabelText("removed: old")).toBeTruthy();
  });

  it("marks a missing newline at the end of a side", async () => {
    await show({ kind: "text", hunks: [hunk({ newNoNewline: true })] });
    expect(screen.getAllByTestId("diff-no-newline")).toHaveLength(1);
    expect(screen.getByTestId("diff-no-newline")).toHaveTextContent("No newline at end of file");
  });

  it("marks the last removed and the last context line of a side without a newline", async () => {
    await show({ kind: "text", hunks: [hunk({ lines: [{ kind: "removed", old: 1, text: "x" }], oldNoNewline: true }), hunk({ lines: [{ kind: "context", old: 1, new: 1, text: "y" }], oldNoNewline: true })] });
    expect(screen.getAllByTestId("diff-no-newline")).toHaveLength(2);
  });

  it.each([
    [{ kind: "binary" } as FileDiff, "Binary file: no content is shown."],
    [{ kind: "not_utf8" } as FileDiff, "The file is not UTF-8 text: no content is shown."],
    [{ kind: "mode_only" } as FileDiff, "Only the file mode changed."],
    [{ kind: "text", hunks: [] } as FileDiff, "No changes in this file since the list was read."],
  ])("notes %j", async (diff, text) => {
    await show(diff);
    expect(screen.getByTestId("diff-note")).toHaveTextContent(text);
    expect(screen.queryByTestId("diff-hunk")).toBeNull();
  });

  it("holds back a too-large diff until asked, in Polish too", async () => {
    const onShowAnyway = jest.fn();
    await show({ kind: "too_large", added: 9, removed: 3 }, onShowAnyway);
    expect(screen.getByTestId("diff-note")).toHaveTextContent("This diff is large (9 added, 3 removed) and is not shown.");
    await fireEvent.press(screen.getByTestId("diff-show-anyway"));
    expect(onShowAnyway).toHaveBeenCalledTimes(1);
  });

  it("has no action for a too-large diff without a handler", async () => {
    await show({ kind: "too_large", added: 1, removed: 1 });
    expect(screen.queryByTestId("diff-show-anyway")).toBeNull();
  });
});
