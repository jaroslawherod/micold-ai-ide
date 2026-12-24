// #2370: a large diff mounts its first lines and those that carry a comment; the rest is plain text
// until scrolled to, so the view holds and re-renders what is looked at.
import React from "react";
import { act, screen } from "@testing-library/react-native";
import { mockLargeDiff } from "../../../../../packages/protocol/src/mock/fixture";
import { DiffView } from "../../../src/features/review/DiffView";
import type { CommentTools } from "../../../src/features/review/LineComments";
import { fakeViewport } from "../../support/fakeViewport";
import { renderWithApi } from "../../support/renderWithApi";

let viewport: ReturnType<typeof fakeViewport>;
beforeEach(() => (viewport = fakeViewport()));
afterEach(() => viewport.restore());

const tools: CommentTools = {
  comments: [{ id: "c1", path: "a.ts", side: "new", start: 1500, end: 1500, quote: ["const value1500 = compute(1500); // line 1500"], text: "far down", status: "draft" }],
  busy: false,
  onAdd: async () => true,
  onEdit: async () => true,
  onDelete: async () => true,
};

it("mounts the first lines and a commented line far down, the rest as text until scrolled to", async () => {
  await renderWithApi(<DiffView diff={mockLargeDiff(2000)} comments={tools} />).view;
  // 300 lines eagerly, and the run of 100 that holds the comment.
  expect(screen.getAllByTestId("diff-line-added")).toHaveLength(400);
  expect(screen.getByTestId("review-comment")).toHaveTextContent("far down", { exact: false });
  expect(screen.queryByTestId("comments-off-diff")).toBeNull();
  await act(async () => viewport.scrollToAll());
  expect(screen.queryByTestId("diff-deferred")).toBeNull();
  expect(screen.getAllByTestId("diff-line-added")).toHaveLength(2000);
});
