// 2377 (spec edge case "a very large message", plan *Never throw*): a 300 KB message of mixed blocks
// renders without throwing. Its own file, so the heap it needs stays out of Markdown.test.tsx.
import React from "react";
import { screen } from "@testing-library/react-native";
import { Markdown } from "../../../../../src/features/sessions/transcript/markdown";
import { renderWithApi } from "../../../../support/renderWithApi";

// The case mounts and unmounts about 30k test-renderer elements: 4.5 s alone under coverage, past
// the 5 s default on CI's parallel run. The limit covers the cleanup hook too.
jest.setTimeout(30_000);

it("renders a 300 KB message of mixed blocks without throwing", async () => {
  const chunk = "# Title\n\nSome **bold** text with `code` and [a link](https://e.x).\n\n- item\n  - sub\n\n> quote\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```ts\nconst a = 1;\n```\n\n";
  const source = chunk.repeat(Math.ceil(300_000 / chunk.length));
  await expect(renderWithApi(<Markdown source={source} />).view.then(() => undefined)).resolves.toBeUndefined();
  expect(screen.getAllByTestId("md-table").length).toBeGreaterThan(100);
});
