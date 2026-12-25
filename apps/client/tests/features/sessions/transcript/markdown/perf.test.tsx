// 2377 T042 (SC-005, research R7): once a 500-message transcript is on screen, changing one message
// costs at most 1.2 x what the renderer it replaced costs for the same update, highlighting on.
// First mount is not measured here (D13); the 100 KB message case is in perfLarge.test.tsx, in its
// own jest process to stay within a small heap.
import { compareUpdates, RATIO } from "../../../../support/updateCost";

// Two mounts of 500 messages and 12 updates.
jest.setTimeout(120_000);

const KINDS = [
  (i: number) => `Message ${i}: some **bold**, *italic*, ~~gone~~ and \`inline code\`, with a [link](https://e.x/${i}).`,
  (i: number) => `- step ${i}\n  - nested *a*\n  - nested **b**\n- step ${i + 1}\n\n1. first\n2. second`,
  (i: number) => `| name | value |\n|---|---:|\n| row ${i} | ${i * 2} |\n| other | **${i}** |`,
  (i: number) => `## Heading ${i}\n\n\`\`\`ts\nexport function f${i}(a: number): number {\n  return a * ${i}; // twice\n}\n\`\`\``,
  (i: number) => `Rust:\n\n\`\`\`rust\nfn main() {\n    let x: u32 = ${i};\n    println!("{}", x);\n}\n\`\`\``,
];
const CORPUS = Array.from({ length: 500 }, (_, i) => KINDS[i % KINDS.length]!(i));

it("updates one message of a 500-message transcript within 1.2 x the legacy renderer (SC-005)", async () => {
  const changeOne = (texts: readonly string[], run: number) => {
    const next = [...texts];
    next[250] = `Changed in run ${run}: **bold** and \`code\`.`;
    return next;
  };
  expect((await compareUpdates("update 1 of 500", CORPUS, changeOne)).ratio).toBeLessThanOrEqual(RATIO);
});
