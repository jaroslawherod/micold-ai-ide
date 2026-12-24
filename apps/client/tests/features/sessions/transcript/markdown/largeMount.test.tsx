// #2557: mounting one 300 KB message stays within a bound of time and memory, because only its first
// part is mounted until the rest is scrolled to. Mounted in full it did not fit a 768 MB heap. Its own
// file, so the heap it measures is this case's.
import React from "react";
import { act, screen } from "@testing-library/react-native";
import { Markdown } from "../../../../../src/features/sessions/transcript/markdown";
import { fakeViewport } from "../../../../support/fakeViewport";
import { renderWithApi } from "../../../../support/renderWithApi";

jest.setTimeout(30_000);

/** The most a mount may add to the heap, and take, on a loaded CI runner under coverage. */
const HEAP_MB = 250;
const MOUNT_MS = 8_000;

const chunk = "# Title\n\nSome **bold** text with `code` and [a link](https://e.x).\n\n- item\n  - sub\n\n> quote\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```ts\nconst a = 1;\n```\n\n";
const SOURCE = chunk.repeat(Math.ceil(300_000 / chunk.length));

let viewport: ReturnType<typeof fakeViewport>;
beforeEach(() => (viewport = fakeViewport()));
afterEach(() => viewport.restore());

it("mounts a 300 KB message within the bound, its far part as source until scrolled to", async () => {
  const before = process.memoryUsage().heapUsed;
  const start = performance.now();
  await renderWithApi(<Markdown source={SOURCE} />).view;
  const ms = performance.now() - start;
  const mb = (process.memoryUsage().heapUsed - before) / 1e6;
  console.log(`mount 300 KB: ${ms.toFixed(0)} ms, +${mb.toFixed(0)} MB`);
  expect(ms).toBeLessThan(MOUNT_MS);
  expect(mb).toBeLessThan(HEAP_MB);
  // About the first 12 KB as markdown; all the rest is there as written.
  const mounted = screen.getAllByTestId("md-table").length;
  expect(mounted).toBeLessThan(150);
  expect(screen.getAllByTestId("md-deferred").length).toBeGreaterThan(50);
});

it("mounts a part in full once it comes near the screen", async () => {
  await renderWithApi(<Markdown source={chunk.repeat(150)} />).view;
  const before = screen.getAllByTestId("md-table").length;
  await act(async () => viewport.scrollToAll());
  expect(screen.queryByTestId("md-deferred")).toBeNull();
  expect(screen.getAllByTestId("md-table")).toHaveLength(150);
  expect(before).toBeLessThan(150);
});

it("mounts the end of a long message in full at once: it is what is on screen", async () => {
  // A short last part, so the tail spans two.
  await renderWithApi(<Markdown source={`${chunk.repeat(150)}The end.`} />).view;
  const deferred = screen.getAllByTestId("md-deferred").map((part) => JSON.stringify(part.props.children));
  expect(deferred.filter((text) => text.includes("The end."))).toEqual([]);
  expect(screen.getByText("The end.")).toBeTruthy();
});

it("leaves a huge block near the end as source until scrolled to", async () => {
  // One fence several runs long, just above the last part.
  const fence = `\`\`\`\n${"huge line\n".repeat(10_000)}\`\`\``;
  await renderWithApi(<Markdown source={`${chunk.repeat(150)}${fence}\n\nThe end.`} />).view;
  const deferred = screen.getAllByTestId("md-deferred").map((part) => JSON.stringify(part.props.children));
  expect(deferred.filter((text) => text.includes("huge line"))).toHaveLength(1);
  expect(screen.getByText("The end.")).toBeTruthy();
});
