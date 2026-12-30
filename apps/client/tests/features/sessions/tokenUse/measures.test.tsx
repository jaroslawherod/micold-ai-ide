// The measurements of the page Token use (#3141, US6, contracts/ui.md 8).
import { act, cleanup, fireEvent, screen, within } from "@testing-library/react-native";
import type { TokenUseView } from "@micold/protocol";
import { COORDINATOR, PROJECT, settle, show } from "./render";

const card = (part: string) => within(screen.getByTestId(`token-use-${part}`));

const none = (view: TokenUseView): TokenUseView => ({
  ...view,
  measures: { startup: [], peak: null, rebuilds: [], rebuild_causes: [], causes_at_least: false, compactions: [], agents: [], failed: [], ci_rounds: [], more_rebuilds: false, more_compactions: false, more_agents: false },
});

describe("Token use: measurements", () => {
  it("lists what a context starts with and marks what was never used", async () => {
    await show(PROJECT);
    expect(card("startup").getByText("Instructions: CLAUDE.md")).toBeTruthy();
    expect(card("startup").getByText("MCP server: claude-docs")).toBeTruthy();
    // The word, on each of the three parts no session used; never on instructions.
    expect(card("startup").getAllByText("not used")).toHaveLength(3);
  });

  it("shows the largest context and each compaction with the size before and after", async () => {
    await show(PROJECT);
    expect(card("context").getByText(/Largest context: 148,000 tokens/)).toBeTruthy();
    const compactions = card("context");
    expect(compactions.getByText("31,000")).toBeTruthy();
    expect(compactions.getByText("Automatic")).toBeTruthy();
  });

  it("shows each cache rebuild with what it wrote and why, and the causes summed", async () => {
    await show(PROJECT);
    expect(card("rebuilds").getAllByText("A pause").length).toBeGreaterThan(0);
    expect(card("rebuilds").getAllByText("A compaction or clear").length).toBeGreaterThan(0);
    expect(card("rebuilds").getAllByText("92,000").length).toBeGreaterThan(0);
  });

  it("shows subagents, failed calls and CI fix rounds", async () => {
    await show(PROJECT);
    expect(card("agents").getByText("Explore")).toBeTruthy();
    expect(card("agents").getByText("1,900")).toBeTruthy();
    expect(card("failed").getByText("Bash")).toBeTruthy();
    expect(card("failed").getByText("21,000")).toBeTruthy();
    expect(card("rounds").getByText("Round 2")).toBeTruthy();
  });

  it("a coordinator has no CI fix rounds", async () => {
    await show(COORDINATOR);
    expect(screen.getByTestId("token-use-measures")).toBeTruthy();
    expect(screen.queryByTestId("token-use-rounds")).toBeNull();
  });

  it("says one line for each measurement that has nothing", async () => {
    await show(PROJECT, {}, none);
    for (const text of ["Nothing was recorded at the start.", "No context was measured.", "The context was never compacted.", "The cache was never rebuilt.", "No subagent ran.", "No tool call failed.", "No CI fix round."]) expect(screen.getByText(text)).toBeTruthy();
  });

  it("says that only the largest are listed", async () => {
    await show(PROJECT, {}, (v) => ({ ...v, measures: { ...v.measures, more_agents: true, more_compactions: true } }));
    expect(card("agents").getByText("Only the 20 largest are listed.")).toBeTruthy();
    expect(card("context").getByText("Only the 20 latest are listed.")).toBeTruthy();
  });

  it("says in its help what the figures mean", async () => {
    await show(PROJECT);
    await act(async () => void fireEvent.press(screen.getByRole("button", { name: "About: Measurements" })));
    await settle();
    expect(screen.getByText(/not used means/i)).toBeTruthy();
  });
});

describe("Token use: figures that stand for more", () => {
  it("says that the sums by cause are lower bounds when rebuilds were not kept", async () => {
    await show(PROJECT);
    expect(screen.queryByText(/counts and sizes by cause are at least these/)).toBeNull();
    await cleanup();
    await show(PROJECT, {}, (v) => ({ ...v, measures: { ...v.measures, causes_at_least: true } }));
    expect(card("rebuilds").getByText(/counts and sizes by cause are at least these/)).toBeTruthy();
  });

  it("reads the compact tokens of subagents and of Micold's tool outputs by their whole numbers", async () => {
    await show(PROJECT, {}, (v) => ({ ...v, subagents: { ...v.subagents, total: 2_100_000 }, micold_tool_outputs: 3_400_000 }));
    expect(screen.getByText(/Of these, subagents: 2\.1M tokens/).props.accessibilityLabel).toContain("2,100,000");
    expect(screen.getByText(/Its tools' outputs, 3\.4M tokens/).props.accessibilityLabel).toContain("3,400,000");
  });

  it("reads a compact largest context by its whole number", async () => {
    await show(PROJECT, {}, (v) => ({ ...v, measures: { ...v.measures, peak: { tokens: 1_480_000, at: 1 } } }));
    expect(card("context").getByText(/Largest context: 1\.5M/).props.accessibilityLabel).toContain("1,480,000");
  });
});
