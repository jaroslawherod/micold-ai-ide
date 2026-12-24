// Times an update of mounted markdown with the new and the legacy renderer (#2377 SC-005, research
// R7): the cost a streaming chunk or a changed message adds once a transcript is on screen.
import React from "react";
import { act } from "@testing-library/react-native";
import { Markdown } from "../../src/features/sessions/transcript/markdown";
import { LegacyMarkdown } from "./legacyMarkdown";
import { renderWithApi } from "./renderWithApi";

export type Renderer = (props: { source: string }) => React.ReactElement | null;
export const NEW: Renderer = ({ source }) => <Markdown source={source} />;
export const LEGACY: Renderer = LegacyMarkdown;

/** SC-005: an update with the new renderer costs at most this many times the legacy one. */
export const RATIO = 1.2;
const RUNS = 5;

function Transcript({ Render, texts }: { Render: Renderer; texts: readonly string[] }) {
  return (
    <>
      {texts.map((text, i) => (
        <Render key={i} source={text} />
      ))}
    </>
  );
}

const median = (values: number[]) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)]!;

/**
 * Median milliseconds of `RUNS` updates of `initial` with `Render`, after one discarded warm-up
 * update; `step(texts, run)` builds the texts of each update. Mounted once, unmounted after.
 */
async function updateCost(
  Render: Renderer,
  initial: readonly string[],
  step: (texts: readonly string[], run: number) => string[],
): Promise<number> {
  const { view, rerender } = renderWithApi(<Transcript Render={Render} texts={initial} />);
  const rendered = await view;
  let texts = initial;
  const times: number[] = [];
  for (let run = 0; run <= RUNS; run++) {
    texts = step(texts, run);
    const next = texts;
    const start = performance.now();
    await act(async () => rerender(<Transcript Render={Render} texts={next} />));
    if (run > 0) times.push(performance.now() - start);
  }
  await rendered.unmount();
  return median(times);
}

/** The median update cost of each renderer, legacy first, and their ratio; logged for the PR. */
export async function compareUpdates(
  label: string,
  initial: readonly string[],
  step: (texts: readonly string[], run: number) => string[],
): Promise<{ fresh: number; legacy: number; ratio: number }> {
  const legacy = await updateCost(LEGACY, initial, step);
  const fresh = await updateCost(NEW, initial, step);
  const result = { fresh, legacy, ratio: fresh / legacy };
  console.log(`perf ${label}: new ${fresh.toFixed(0)} ms, legacy ${legacy.toFixed(0)} ms, ratio ${result.ratio.toFixed(2)}`);
  return result;
}
