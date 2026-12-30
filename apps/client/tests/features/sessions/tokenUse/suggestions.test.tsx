// The suggestions of the page Token use and what became of them (#3141, US7, US8, contracts/ui.md 4).
import { act, cleanup, fireEvent, screen, within } from "@testing-library/react-native";
import type { TokenSubject } from "@micold/protocol";
import { localeStore } from "../../../../src/i18n/localeStore";
import { COORDINATOR, PROJECT, settle, show } from "./render";

const press = async (node: ReturnType<typeof screen.getByTestId>) => {
  await act(async () => void fireEvent.press(node));
  await settle();
};
const card = () => within(screen.getByTestId("token-use-suggestions"));
const rows = () => screen.queryAllByTestId(/^token-use-suggestion-(?!menu)[a-z_]+-/);
const row = (rule: string, key: string) => within(screen.getByTestId(`token-use-suggestion-${rule}-${key}`));
const showAll = () => press(screen.getByTestId("token-use-suggestions-all"));
const menu = async (testID: string, item: string) => {
  await press(screen.getByTestId(testID));
  await press(screen.getByTestId(item));
};
const today = () => new Date().toISOString().slice(0, 10);

const SENTENCES: [string, string, string, string][] = [
  ["oversized_output", "cargo test", "Long outputs of “cargo test”", "Limit or filter the output, or read a part of it."],
  ["read_again", "apps/client/src/features/sessions/transcript/ToolCallBlock/RenderedOutputWithAVeryLongName.test.tsx", "read again and again", "Say in the instructions what the file is needed for, or keep it in context."],
  ["ci_fixes", "ci_fixes", "Repeated CI fixes", "Run the failed check before the pull request is reported."],
  ["never_used", "server:claude-docs", "MCP server “claude-docs” is never used", "Remove or disable it, or load it on demand."],
  ["cache_rebuilt", "pause", "Cache rebuilt after a pause", "Wait outside the session, or compact before a long wait."],
  ["subagent_return", "Explore", "“Explore” subagents return too much", "Ask it for a summary or a file."],
];

describe("Token use: suggestions", () => {
  afterEach(() => localeStore.getState().setLocale("en"));

  it("says for each rule what was found and what to change, with its owner and saving", async () => {
    await show(PROJECT);
    await showAll();
    for (const [rule, key, what, change] of SENTENCES) {
      expect(row(rule, key).getByText(new RegExp(what))).toBeTruthy();
      expect(row(rule, key).getByText(change, { exact: false })).toBeTruthy();
    }
    expect(row("cache_rebuilt", "pause").getByText("Micold")).toBeTruthy();
    expect(row("oversized_output", "cargo test").getByText("Project")).toBeTruthy();
    expect(row("oversized_output", "cargo test").getByText("Found in 7 tasks. The largest: cargo test -p micold-core token_use -- --nocapture", { exact: false })).toBeTruthy();
  });

  it("reads a compact saving by its whole numbers, and a rebuild as weighted only", async () => {
    await show(PROJECT);
    await showAll();
    const saving = row("oversized_output", "cargo test").getByText(/Would have saved about 2\.1M tokens \(310,000 weighted\), estimate/);
    expect(saving.props.accessibilityLabel).toContain("2,100,000");
    expect(row("cache_rebuilt", "pause").getByText(/Would have saved about 21,000 weighted tokens, estimate. The plain count stays the same/)).toBeTruthy();
  });

  it("says in Polish what was found", async () => {
    localeStore.getState().setLocale("pl");
    await show(PROJECT);
    await showAll();
    expect(row("oversized_output", "cargo test").getByText("Długie wyniki „cargo test”")).toBeTruthy();
    expect(row("read_again", SENTENCES[1]![1]).getByText(/czytany w kółko/)).toBeTruthy();
    expect(row("never_used", "server:claude-docs").getByText(/nigdy nie jest używany/)).toBeTruthy();
    expect(row("cache_rebuilt", "pause").getByText(/Pamięć podręczna/)).toBeTruthy();
    expect(row("subagent_return", "Explore").getByText(/zwracają za dużo/)).toBeTruthy();
    expect(row("ci_fixes", "ci_fixes").getByText(/Powtarzane poprawki CI/)).toBeTruthy();
  });

  it("links to the evidence, and none for a part never used", async () => {
    await show(PROJECT);
    await showAll();
    expect(row("oversized_output", "cargo test").getByRole("link", { name: "Show the evidence" })).toBeTruthy();
    expect(row("ci_fixes", "ci_fixes").getByRole("link", { name: "Show the evidence" })).toBeTruthy();
    expect(row("never_used", "server:claude-docs").queryByRole("link")).toBeNull();
  });

  it("shows 5, then all, says that savings overlap and shows no sum", async () => {
    await show(PROJECT);
    expect(rows()).toHaveLength(5);
    expect(card().getByText("Savings can overlap; do not add them up.")).toBeTruthy();
    expect(card().queryByText(/in total|altogether/i)).toBeNull();
    await showAll();
    expect(rows()).toHaveLength(7);
    expect(screen.queryByTestId("token-use-suggestions-all")).toBeNull();
  });

  it("says that nothing stands out", async () => {
    await show(PROJECT, {}, (v) => ({ ...v, suggestions: [], done: [], not_useful: [] }));
    expect(card().getByText("Nothing stands out.")).toBeTruthy();
    expect(screen.queryByTestId("token-use-suggestions-all")).toBeNull();
  });

  it("offers a viewer no actions, nor a task's or a session's page", async () => {
    const session: TokenSubject = { kind: "session", id: "use-coordinator-1" };
    await show(session);
    expect(rows().length).toBeGreaterThan(0);
    expect(screen.queryByTestId(/^token-use-suggestion-menu-/)).toBeNull();
    await cleanup();
    const { mock } = await show(PROJECT);
    expect(screen.queryAllByTestId(/^token-use-suggestion-menu-/).length).toBeGreaterThan(0);
    await act(async () => mock.control.setRole("viewer"));
    expect(screen.queryByTestId(/^token-use-suggestion-menu-/)).toBeNull();
  });
});

describe("Token use: done and not useful", () => {
  const at = "oversized_output-cargo test";

  it("marks one done with today, and no later day", async () => {
    const { mock } = await show(PROJECT);
    const mark = jest.spyOn(mock.api.orchestrator, "markSuggestion");
    await menu(`token-use-suggestion-menu-${at}`, "suggestion-done");
    const field = screen.getByTestId("token-use-done-date");
    expect(field.props.value).toBe(today());
    await act(async () => void fireEvent.changeText(field, "2999-01-01"));
    expect(screen.getByText("Enter a date up to today, as YYYY-MM-DD.")).toBeTruthy();
    await press(screen.getByTestId("token-use-done-confirm"));
    expect(mark).not.toHaveBeenCalled();
    await act(async () => void fireEvent.changeText(field, today()));
    await press(screen.getByTestId("token-use-done-confirm"));
    expect(mark).toHaveBeenCalledWith(PROJECT, "oversized_output", "cargo test", { done: Math.floor(Date.now() / 86_400_000) });
    expect(screen.queryByTestId(`token-use-suggestion-${at}`)).toBeNull();
  });

  it("marks one not useful and takes it back", async () => {
    await show(PROJECT);
    await menu(`token-use-suggestion-menu-${at}`, "suggestion-not-useful");
    expect(screen.queryByTestId(`token-use-suggestion-${at}`)).toBeNull();
    await press(screen.getByRole("button", { name: "Not useful (2)" }));
    await menu(`token-use-mark-menu-${at}`, "suggestion-open");
    expect(screen.getByTestId(`token-use-suggestion-${at}`)).toBeTruthy();
  });

  it("lists the done ones folded, with the medians, what is missing, still occurring and left out", async () => {
    await show(PROJECT);
    expect(screen.queryByTestId("token-use-done-oversized_output-grep")).toBeNull();
    await press(screen.getByRole("button", { name: "Done (2)" }));
    const grep = within(screen.getByTestId("token-use-done-oversized_output-grep"));
    expect(grep.getByText("Done on 2026-12-20")).toBeTruthy();
    expect(grep.getByText("Still occurs.")).toBeTruthy();
    expect(grep.getByText("Medians per task.")).toBeTruthy();
    expect(grep.getByText("Before: 12 tasks")).toBeTruthy();
    expect(grep.getByText("After: 5 tasks")).toBeTruthy();
    expect(grep.getByText("Difference")).toBeTruthy();
    // The saving, the total and the weighted total: after less before.
    expect(grep.getByText("-40,000")).toBeTruthy();
    expect(grep.getByText("-300,000")).toBeTruthy();
    expect(grep.getByText("-80,000")).toBeTruthy();
    expect(grep.getByText("1.2M")).toBeTruthy();
    expect(grep.getByText("1 task with this only within other names was left out.")).toBeTruthy();
    const readme = within(screen.getByTestId("token-use-done-read_again-README.md"));
    expect(readme.getByText("Needs 2 more tasks after that day.")).toBeTruthy();
    expect(readme.queryByText("Difference")).toBeNull();
    expect(readme.queryByText("Still occurs.")).toBeNull();
  });

  it("compares a coordinator's days per turn", async () => {
    await show(COORDINATOR);
    await press(screen.getByRole("button", { name: "Done (1)" }));
    const cat = within(screen.getByTestId("token-use-done-oversized_output-cat"));
    expect(cat.getByText("Medians per turn.")).toBeTruthy();
    expect(cat.getByText("Before: 6 days")).toBeTruthy();
  });

  it("keeps a viewer from taking a mark back", async () => {
    const { mock } = await show(PROJECT);
    await act(async () => mock.control.setRole("viewer"));
    await press(screen.getByRole("button", { name: "Done (2)" }));
    expect(screen.queryByTestId(/^token-use-mark-menu-/)).toBeNull();
  });

  it("keeps the done and not useful lists where the period has no requests", async () => {
    await show(PROJECT, {}, (v) => ({ ...v, nothing: "none_in_period", suggestions: [] }));
    expect(screen.getByTestId("token-use-empty-none_in_period")).toBeTruthy();
    expect(screen.queryByText("Nothing stands out.")).toBeNull();
    await press(screen.getByRole("button", { name: "Done (2)" }));
    expect(screen.getByTestId("token-use-done-oversized_output-grep")).toBeTruthy();
    expect(screen.getByRole("button", { name: /Not useful \(\d+\)/ })).toBeTruthy();
    await cleanup();
    await show(PROJECT, {}, (v) => ({ ...v, nothing: "none_in_period", suggestions: [], done: [], not_useful: [] }));
    expect(screen.queryByTestId("token-use-suggestions")).toBeNull();
  });
});
