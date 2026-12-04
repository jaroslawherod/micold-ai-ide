// #2061 M5f1 T136: reviewed marks in the Changes view over the mock API: a row says "reviewed" or
// "changed since review", the header counts the reviewed files, and a toggle above the selected
// file's diff marks or unmarks it; a refused mark is shown in words.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError, type Location, type Project } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { ChangesView } from "../../src/features/changes/ChangesView";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

jest.setTimeout(20_000);

type Mock = ReturnType<typeof createMockApi>;
const project = { id: "d1-p1", daemonId: "d1", name: "app" } as unknown as Project;
const worktree = { id: "d1-p1-l2", projectId: "d1-p1", name: "feat", branch: "feature", isDefault: false } as unknown as Location;

async function settle() {
  await act(async () => {});
  await act(async () => {});
}
async function open(mock: Mock = createMockApi()) {
  const { view } = renderWithApi(<ChangesView project={project} location={worktree} onClose={jest.fn()} />, mock);
  await view;
  await settle();
  return mock;
}
const row = (path: string) => screen.getAllByTestId("changed-file").find((r) => within(r).queryByText(path) !== null)!;
async function select(path: string) {
  await fireEvent.press(row(path));
  await settle();
}

describe("Reviewed marks in the Changes view (#2061 M5f1)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("marks the selected file reviewed, counts it, and unmarks it", async () => {
    await open();
    expect(screen.getByTestId("review-progress")).toHaveTextContent("0 of 6 files reviewed");
    await select("src/app.ts");
    await fireEvent.press(screen.getByTestId("review-mark"));
    await settle();
    expect(within(row("src/app.ts")).getByTestId("changed-file-review")).toHaveTextContent("reviewed");
    expect(row("src/app.ts").props.accessibilityLabel).toMatch(/, reviewed$/);
    expect(screen.getByTestId("review-progress")).toHaveTextContent("1 of 6 files reviewed");
    expect(screen.getByTestId("review-mark")).toHaveTextContent("Unmark reviewed");
    await fireEvent.press(screen.getByTestId("review-mark"));
    await settle();
    expect(within(row("src/app.ts")).queryByTestId("changed-file-review")).toBeNull();
    expect(screen.getByTestId("review-mark")).toHaveTextContent("Mark reviewed");
  });

  it("says a file changed since its mark, and marks it again", async () => {
    const mock = createMockApi();
    const marks = [{ path: "src/app.ts", current: false }];
    mock.api.orchestrator.getReview = async () => ({ comments: [], sending: false, marks });
    const setReviewed = jest.spyOn(mock.api.orchestrator, "setReviewed");
    await open(mock);
    expect(within(row("src/app.ts")).getByTestId("changed-file-review")).toHaveTextContent("changed since review");
    expect(screen.getByTestId("review-progress")).toHaveTextContent("0 of 6 files reviewed");
    await select("src/app.ts");
    expect(screen.getByTestId("review-mark")).toHaveTextContent("Mark reviewed again");
    await fireEvent.press(screen.getByTestId("review-mark"));
    await settle();
    expect(setReviewed).toHaveBeenCalledWith("d1", "d1-p1", "d1-p1-l2", "src/app.ts", true);
  });

  it("ignores a pull request's mark on the same path", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.getReview = async () => ({ comments: [], sending: false, marks: [{ path: "src/app.ts", pr: 7, current: true }] });
    await open(mock);
    expect(within(row("src/app.ts")).queryByTestId("changed-file-review")).toBeNull();
  });

  it("shows a refused mark in words and keeps the file unmarked", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.setReviewed = async () => {
      throw new ApiError("refused", "not_changed");
    };
    await open(mock);
    await select("src/app.ts");
    await fireEvent.press(screen.getByTestId("review-mark"));
    await settle();
    expect(screen.getByTestId("review-error")).toHaveTextContent("This file has no change to mark as reviewed.");
    expect(within(row("src/app.ts")).queryByTestId("changed-file-review")).toBeNull();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open();
    await select("src/app.ts");
    expect(screen.getByTestId("review-mark")).toHaveTextContent("Oznacz jako przejrzany");
    expect(screen.getByTestId("review-progress")).toHaveTextContent("Przejrzano 0 z 6 plików");
  });
});
