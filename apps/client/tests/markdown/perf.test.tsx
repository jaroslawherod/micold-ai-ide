// 2377 T042 (SC-005, research R7, spec edge case "a very large message"): rendering a 500-message
// transcript, and one 300 KB message, with the new renderer takes at most 1.2 x the time of the
// renderer it replaced, on the same content, highlighting on. Fresh mounts, interleaved, median of 5.
import React from "react";
import { Markdown } from "../../src/components/markdown";
import { LegacyMarkdown } from "../support/legacyMarkdown";
import { renderWithApi } from "../support/renderWithApi";

// 24 mounts of 500 messages, and 12 of a 300 KB one.
jest.setTimeout(300_000);

const RATIO = 1.2;

const KINDS = [
  (i: number) => `Message ${i}: some **bold**, *italic*, ~~gone~~ and \`inline code\`, with a [link](https://e.x/${i}).`,
  (i: number) => `- step ${i}\n  - nested *a*\n  - nested **b**\n- step ${i + 1}\n\n1. first\n2. second`,
  (i: number) => `| name | value |\n|---|---:|\n| row ${i} | ${i * 2} |\n| other | **${i}** |`,
  (i: number) => `## Heading ${i}\n\n\`\`\`ts\nexport function f${i}(a: number): number {\n  return a * ${i}; // twice\n}\n\`\`\``,
  (i: number) => `Rust:\n\n\`\`\`rust\nfn main() {\n    let x: u32 = ${i};\n    println!("{}", x);\n}\n\`\`\``,
];
const CORPUS = Array.from({ length: 500 }, (_, i) => KINDS[i % KINDS.length]!(i));

const CHUNK =
  "# Title\n\nSome **bold** text with `code` and [a link](https://e.x).\n\n- item\n  - sub\n\n> quote\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```ts\nconst a = 1;\n```\n\n";
const LARGE = CHUNK.repeat(Math.ceil(300_000 / CHUNK.length));

type Renderer = (props: { source: string }) => React.ReactElement | null;
const NEW: Renderer = ({ source }) => <Markdown source={source} />;
const LEGACY: Renderer = LegacyMarkdown;

/** Milliseconds to mount `texts` with `Render`, from a fresh mount; unmounted after. */
async function mount(Render: Renderer, texts: string[]): Promise<number> {
  const start = performance.now();
  const { view } = renderWithApi(
    <>
      {texts.map((text, i) => (
        <Render key={i} source={text} />
      ))}
    </>,
  );
  const rendered = await view;
  const ms = performance.now() - start;
  await rendered.unmount();
  return ms;
}

const median = (values: number[]) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)]!;

/** Median mount times of the new and the legacy renderer, interleaved, after one warm-up each. */
async function compare(texts: string[]): Promise<{ fresh: number; legacy: number; ratio: number }> {
  await mount(NEW, texts);
  await mount(LEGACY, texts);
  const fresh: number[] = [];
  const legacy: number[] = [];
  for (let run = 0; run < 5; run++) {
    fresh.push(await mount(NEW, texts));
    legacy.push(await mount(LEGACY, texts));
  }
  const result = { fresh: median(fresh), legacy: median(legacy), ratio: median(fresh) / median(legacy) };
  // The PR records these when a run is noisy (T042).
  console.log(`perf ${texts.length} message(s): new ${result.fresh.toFixed(0)} ms, legacy ${result.legacy.toFixed(0)} ms, ratio ${result.ratio.toFixed(2)}`);
  return result;
}

describe("Markdown render cost", () => {
  it("mounts a 500-message transcript within 1.2 x the legacy renderer (SC-005)", async () => {
    expect((await compare(CORPUS)).ratio).toBeLessThanOrEqual(RATIO);
  });

  it("mounts a 300 KB message within 1.2 x the legacy renderer (edge case: a very large message)", async () => {
    expect((await compare([LARGE])).ratio).toBeLessThanOrEqual(RATIO);
  });
});
