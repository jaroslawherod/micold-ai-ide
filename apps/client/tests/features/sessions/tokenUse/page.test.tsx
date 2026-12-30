// The page Token use (#3141, contracts/ui.md): content, states, numbers and the live reload.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ApiError } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import en from "../../../../src/i18n/en.json";
import pl from "../../../../src/i18n/pl.json";
import { localeStore } from "../../../../src/i18n/localeStore";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { formatTokens } from "../../../../src/features/sessions/tokenUse/format";
import { TokenUsePage, type TokenUsePageProps } from "../../../../src/features/sessions/tokenUse/TokenUsePage";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: jest.fn() }));
const dims = require("react-native/Libraries/Utilities/useWindowDimensions").default as jest.Mock;
const WIDE = { width: 1280, height: 900, scale: 1, fontScale: 1 };
dims.mockReturnValue(WIDE);

const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 0))));

async function show(props: Partial<TokenUsePageProps> = {}, mock = createMockApi()) {
  mock.control.pushChange({ kind: "upsert", entity: { type: "task", value: { id: "t-1", title: "Fix the flaky test", project: "p", coordinator: "c", phase: "done" } as never } });
  const onOpen = jest.fn();
  const onBack = jest.fn();
  const onSort = jest.fn();
  await renderWithApi(
    <SnapshotProvider>
      <TokenUsePage subject={{ kind: "task", id: "t-1" }} onBack={onBack} onOpen={onOpen} sort="total" onSort={onSort} period="d30" onPeriod={() => undefined} {...props} />
    </SnapshotProvider>,
    mock,
  ).view;
  await settle();
  return { mock, onOpen, onBack, onSort };
}

const order = (ids: string[]) =>
  screen
    .getAllByTestId(/^token-use-/)
    .map((n) => n.props.testID as string)
    .filter((id) => ids.includes(id));

afterEach(() => localeStore.getState().setLocale("en"));

describe("Token use: what a task's page shows", () => {
  it("names the task in the bar and shows the sections in the contract's order", async () => {
    await show();
    expect(screen.getByTestId("token-use-title")).toHaveTextContent("Token use: Fix the flaky test");
    const sections = ["token-use-total", "token-use-parts", "token-use-sources", "token-use-tools", "token-use-sessions"];
    expect(order(sections)).toEqual(sections);
  });

  it("says that the figures are lower bounds", async () => {
    await show();
    expect(screen.getByTestId("token-use-at-least")).toHaveTextContent(/at least/);
    expect(screen.queryByTestId("token-use-removed")).toBeNull();
  });

  it("notes a session that is incomplete and a removed thing", async () => {
    const mock = createMockApi();
    const view = await mock.api.orchestrator.getTokenUse({ kind: "session", id: "d1-p1-l1-s1" }, "all");
    mock.api.orchestrator.getTokenUse = async () => ({ ...view, removed: true, incomplete: [{ session: "s-9", reason: "unreadable", at: null }] });
    await show({}, mock);
    expect(screen.getByTestId("token-use-incomplete")).toHaveTextContent(/s-9/);
    expect(screen.getByTestId("token-use-removed")).toBeTruthy();
  });

  it("writes out the total, its kinds, the weighted figure and the subagents", async () => {
    await show();
    const total = within(screen.getByTestId("token-use-total"));
    expect(total.getByTestId("token-use-total-number")).toHaveTextContent("2.1M");
    for (const name of ["New input", "Written to the cache", "Read from the cache", "Output", "Weighted tokens"]) expect(total.getByText(name)).toBeTruthy();
    expect(total.getByTestId("token-use-subagents")).toHaveTextContent("Of these, subagents: 420,000 tokens");
  });

  it("lists the parts with each CI fix round under CI fixes", async () => {
    await show();
    const rows = ["implementation", "ci_fixes", "ci_fixes-1", "ci_fixes-2", "plan"].map((p) => `token-use-part-${p}`);
    expect(order(rows)).toEqual(rows);
    expect(screen.getByTestId("token-use-part-ci_fixes")).toHaveTextContent(/460,000/);
    expect(screen.getByTestId("token-use-part-ci_fixes-2")).toHaveTextContent(/Round 2/);
    expect(screen.getByTestId("token-use-part-plan")).toHaveTextContent(/claude-opus-5-6, effort high/);
  });

  it("shows four sources, opens their named parts and says estimate at each estimated figure", async () => {
    await show();
    for (const s of ["micold", "harness", "claude_code", "conversation"]) expect(screen.getByTestId(`token-use-source-${s}`)).toBeTruthy();
    expect(screen.getByText("Its tools' outputs, 34,000 tokens, count as conversation.")).toBeTruthy();
    const sources = within(screen.getByTestId("token-use-sources"));
    expect(sources.queryByText("Instructions: CLAUDE.md")).toBeNull();
    await act(async () => void fireEvent.press(screen.getByRole("button", { name: "Named parts of Project harness (4)" })));
    expect(sources.getByText("Instructions: CLAUDE.md")).toBeTruthy();
    expect(within(screen.getByTestId("token-use-source-harness")).getAllByText("estimate").length).toBeGreaterThanOrEqual(4);
  });

  it("shows the tools, the largest outputs and the files read again as a second view", async () => {
    await show();
    expect(screen.getByText("A second view of the same tokens; do not add it to the sources.")).toBeTruthy();
    expect(screen.getByTestId("token-use-tools")).toHaveTextContent(/Read.*820,000/);
    expect(screen.getByTestId("token-use-outputs")).toHaveTextContent(/cargo test -p micold-core/);
    expect(screen.getByTestId("token-use-reads")).toHaveTextContent(/RenderedOutputWithAVeryLongName/);
    expect(screen.getByText("Only the 20 largest are listed.")).toBeTruthy();
  });

  it("marks every column of sizes as an estimate, and the line about Micold's tools (FR-010)", async () => {
    await show();
    for (const head of ["Added (estimate)", "Added and carried (estimate)"]) expect(within(screen.getByTestId("token-use-tools")).getAllByText(head).length).toBeGreaterThan(0);
    for (const head of ["Size (estimate)", "Carried (estimate)", "Weighted tokens (estimate)"]) expect(within(screen.getByTestId("token-use-outputs")).getAllByText(head).length).toBeGreaterThan(0);
    expect(within(screen.getByTestId("token-use-reads")).getAllByText("Size (estimate)").length).toBeGreaterThan(0);
    expect(within(screen.getByTestId("token-use-micold-outputs")).getByText("estimate")).toBeTruthy();
  });

  it("lists two outputs of one request that differ in nothing but their size", async () => {
    const mock = createMockApi();
    const view = await mock.api.orchestrator.getTokenUse({ kind: "session", id: "d1-p1-l1-s1" }, "all");
    const one = view.outputs[0]!;
    mock.api.orchestrator.getTokenUse = async () => ({ ...view, outputs: [one, { ...one, tokens: 1 }] });
    const errors = jest.spyOn(console, "error").mockImplementation(() => {});
    await show({}, mock);
    expect(errors.mock.calls.filter((c) => String(c[0]).includes("same key"))).toEqual([]);
    errors.mockRestore();
  });

  it("says in the tools' help that the model's reasoning cannot be separated", async () => {
    await show();
    await act(async () => void fireEvent.press(screen.getByRole("button", { name: "About: Tool outputs" })));
    await settle();
    expect(screen.getByText(/reasoning about an output is not included and cannot be separated/)).toBeTruthy();
  });

  it("lists a task's sessions, sorts by the column asked and opens a row's page", async () => {
    const { onOpen, onSort } = await show();
    expect(order(["token-use-session-use-worker-1", "token-use-session-use-worker-2"])).toEqual(["token-use-session-use-worker-1", "token-use-session-use-worker-2"]);
    expect(screen.getByTestId("token-use-sessions")).toHaveTextContent(/Session use-work/);
    await act(async () => void fireEvent.press(screen.getByRole("button", { name: "Sort by CI fixes" })));
    expect(onSort).toHaveBeenCalledWith("ci_fixes");
    await act(async () => void fireEvent.press(screen.getByRole("link", { name: /first implementation session/ })));
    expect(onOpen).toHaveBeenCalledWith({ kind: "session", id: "use-worker-1" });
  });

  it("orders the sessions by the sort it is given", async () => {
    await show({ sort: "ci_fixes" });
    expect(order(["token-use-session-use-worker-1", "token-use-session-use-worker-2"])).toEqual(["token-use-session-use-worker-2", "token-use-session-use-worker-1"]);
  });

  it("goes back by its bar", async () => {
    const { onBack } = await show();
    await act(async () => void fireEvent.press(screen.getByTestId("token-use-back")));
    expect(onBack).toHaveBeenCalled();
  });
});

describe("Token use: at phone width", () => {
  afterEach(() => dims.mockReturnValue(WIDE));

  it("gives the bar's title to the name alone and keeps the period's name for a screen reader", async () => {
    dims.mockReturnValue({ ...WIDE, width: 360 });
    await show({ subject: { kind: "project", id: "remote:github.com/acme-org/app" } });
    expect(screen.getByTestId("token-use-title")).toHaveTextContent(/^app$/);
    expect(screen.getByRole("button", { name: "Period: Last 30 days" })).toBeTruthy();
    expect(within(screen.getByTestId("token-use-period")).queryByText("Period")).toBeNull();
  });
});

describe("Token use: states", () => {
  it.each([
    ["not_yet", /Nothing recorded yet.*when the first turn ends/],
    ["before_recording", /before recording began/],
    ["other_cli", /Claude Code only/],
    ["old_daemon", /older version/],
    ["none_in_period", /No requests in this period/],
  ])("%s says why, with no figures", async (nothing, text) => {
    await show({ subject: { kind: "session", id: `use-${nothing}` } });
    expect(screen.getByTestId(`token-use-empty-${nothing}`)).toHaveTextContent(text);
    expect(screen.queryByTestId("token-use-total")).toBeNull();
    expect(screen.queryByTestId("token-use-parts")).toBeNull();
  });

  it("shows the indicator while it loads", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.getTokenUse = () => new Promise(() => undefined);
    await show({}, mock);
    expect(screen.getByTestId("token-use-loading")).toBeTruthy();
  });

  it("says why it failed and asks again on retry", async () => {
    const mock = createMockApi();
    const real = mock.api.orchestrator.getTokenUse.bind(mock.api.orchestrator);
    let fail = true;
    mock.api.orchestrator.getTokenUse = (s, p) => (fail ? Promise.reject(new ApiError("unavailable")) : real(s, p));
    await show({}, mock);
    expect(screen.getByTestId("token-use-failed")).toBeTruthy();
    fail = false;
    await act(async () => void fireEvent.press(screen.getByRole("button", { name: /Retry|Try/ })));
    await settle();
    expect(screen.getByTestId("token-use-total")).toBeTruthy();
  });

  it("says a section without rows in one line", async () => {
    const mock = createMockApi();
    const view = await mock.api.orchestrator.getTokenUse({ kind: "session", id: "d1-p1-l1-s1" }, "all");
    mock.api.orchestrator.getTokenUse = async () => ({ ...view, tools: [], outputs: [], reads: [], sources: [], parts: [] });
    await show({}, mock);
    for (const text of ["No tool was called.", "No output was large enough to list.", "No file was read again.", "No source has tokens.", "No part has tokens."]) expect(screen.getByText(text)).toBeTruthy();
  });
});

describe("Token use: numbers and words", () => {
  it.each([
    ["en", 999_999, "999,999", "999,999"],
    ["en", 1_000_000, "1.0M", "1,000,000"],
    ["pl", 999_999, "999\u00a0999", "999\u00a0999"],
    ["pl", 1_000_000, "1,0\u00a0mln", "1\u00a0000\u00a0000"],
  ])("%s writes %d as %s", (locale, n, shown, whole) => {
    expect(formatTokens(locale, n)).toEqual({ shown, whole });
  });

  it("reads the compact total by its whole number, and in Polish too", async () => {
    localeStore.getState().setLocale("pl");
    await show();
    expect(screen.getByTestId("token-use-total-number")).toHaveTextContent("2,1\u00a0mln");
    expect(screen.getByTestId("token-use-total-number").props.accessibilityLabel).toContain("2\u00a0100\u00a0000");
    expect(screen.getByText("Według źródła")).toBeTruthy();
  });

  it("has every key of the page in both catalogues", () => {
    const of = (c: object) => Object.keys(c).filter((k) => k.startsWith("tokenUse.")).sort();
    expect(of(en).length).toBeGreaterThan(50);
    expect(of(pl)).toEqual(of(en));
  });
});

describe("Token use: live", () => {
  afterEach(() => jest.useRealTimers());

  // A link straight to the page opens it before the connection is up.
  it("asks nothing before the first snapshot", async () => {
    const mock = createMockApi();
    const asked = jest.fn(mock.api.orchestrator.getTokenUse.bind(mock.api.orchestrator));
    mock.api.orchestrator.getTokenUse = asked;
    mock.api.orchestrator.getSnapshot = () => new Promise(() => undefined);
    await show({}, mock);
    expect(asked).not.toHaveBeenCalled();
    expect(screen.getByTestId("token-use-loading")).toBeTruthy();
  });

  it("reloads on a change of what it shows at most every 5 s and keeps the old figures", async () => {
    jest.useFakeTimers();
    const mock = createMockApi();
    const real = mock.api.orchestrator.getTokenUse.bind(mock.api.orchestrator);
    const asked = jest.fn(real);
    mock.api.orchestrator.getTokenUse = asked;
    mock.control.pushChange({ kind: "upsert", entity: { type: "task", value: { id: "t-1", title: "Fix", project: "p", coordinator: "c", phase: "ci" } as never } });
    await renderWithApi(
      <SnapshotProvider>
        <TokenUsePage subject={{ kind: "task", id: "t-1" }} onBack={() => undefined} onOpen={() => undefined} sort="total" onSort={() => undefined} period="d30" onPeriod={() => undefined} />
      </SnapshotProvider>,
      mock,
    ).view;
    const tick = (ms: number) => act(async () => void (await jest.advanceTimersByTimeAsync(ms)));
    await tick(0);
    expect(asked).toHaveBeenCalledTimes(1);

    const change = () => act(async () => mock.control.pushChange({ kind: "token-use", session: "use-worker-1", task: "t-1" } as never));
    await change();
    await change();
    expect(asked).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId("token-use-total")).toBeTruthy();
    await tick(5000);
    expect(asked).toHaveBeenCalledTimes(2);
    // Another task's change asks nothing.
    await act(async () => mock.control.pushChange({ kind: "token-use", session: "x", task: "t-2" } as never));
    await tick(5000);
    expect(asked).toHaveBeenCalledTimes(2);
  });

  it.each([
    ["project", "remote:github.com/acme-org/app", { project: "remote:github.com/acme-org/app" }],
    ["coordinator", "use-removed", { coordinator: "use-removed" }],
    ["coordinator", "use-removed", { handedBy: "use-removed" }],
  ] as const)("reloads a %s's page on a change that names it (%#)", async (kind, id, named) => {
    jest.useFakeTimers();
    const mock = createMockApi();
    const asked = jest.fn(mock.api.orchestrator.getTokenUse.bind(mock.api.orchestrator));
    mock.api.orchestrator.getTokenUse = asked;
    await renderWithApi(
      <SnapshotProvider>
        <TokenUsePage subject={{ kind, id }} onBack={() => undefined} onOpen={() => undefined} sort="total" onSort={() => undefined} period="d30" onPeriod={() => undefined} />
      </SnapshotProvider>,
      mock,
    ).view;
    const tick = (ms: number) => act(async () => void (await jest.advanceTimersByTimeAsync(ms)));
    await tick(0);
    await act(async () => mock.control.pushChange({ kind: "token-use", session: "x", ...named } as never));
    await tick(5000);
    expect(asked).toHaveBeenCalledTimes(2);
  });
});

