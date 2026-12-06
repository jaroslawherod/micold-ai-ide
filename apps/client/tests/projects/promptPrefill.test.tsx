// #2061 T260: a new worktree's first session is offered a first prompt, prefilled from the daemon's
// default prompt template rendered for the worktree and its issue; the user's text is kept and sent
// exactly; a plain terminal is offered none; en and pl.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { Sidebar } from "../../src/features/sidebar/Sidebar";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

jest.setTimeout(20_000);

const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const RENDERED = "Fix #42 Login crashes on an empty password";

/** The session step after a worktree made from issue #42, with the render and the create recorded; `answer` is what the render resolves to. */
async function afterNewWorktree(fromIssue = true, answer: () => Promise<string | null> = async () => RENDERED) {
  const mock = createMockApi();
  const rendered: unknown[][] = [];
  const created: unknown[][] = [];
  const orchestrator = mock.api.orchestrator;
  orchestrator.renderPromptTemplate = (...args) => {
    rendered.push(args);
    return answer();
  };
  const realCreate = orchestrator.createSession;
  orchestrator.createSession = (where, kind, options) => {
    created.push(options === undefined ? [kind] : [kind, options]);
    return realCreate(where, kind, options);
  };
  const { view } = renderWithApi(
    <SnapshotProvider>
      <Sidebar />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  await press(screen.getByRole("button", { name: localeStore.getState().locale === "pl" ? "Nowy worktree w project-11" : "New worktree in project-11" }));
  const dialog = screen.getByTestId("new-worktree-dialog");
  if (fromIssue) {
    await press(within(dialog).getAllByRole("radio")[2]!);
    await press(screen.getByRole("radio", { name: "#42 Login crashes on an empty password" }));
  } else {
    await act(async () => fireEvent.changeText(screen.getByTestId("worktree-branch-name"), "spike"));
  }
  await press(within(dialog).getAllByRole("button").at(-1)!);
  await act(async () => {});
  return { rendered, created };
}

describe("the first prompt of a new worktree's session (#2061 M6c3)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("renders the template for the new worktree and its issue, and sends it with an agent's start", async () => {
    const { rendered, created } = await afterNewWorktree();
    expect(rendered).toHaveLength(1);
    const [, , location, title] = rendered[0]!;
    expect(String(location)).toContain("#");
    expect(title).toBe("Login crashes on an empty password");
    const dialog = screen.getByTestId("new-session-dialog");
    // The daemon's default kind is preselected (2174 FR-010); a terminal takes no prompt.
    await press(within(dialog).getByRole("radio", { name: "Terminal" }));
    expect(within(dialog).queryByTestId("new-session-first-prompt")).toBeNull();
    await press(within(dialog).getByRole("radio", { name: "claude_code" }));
    expect(screen.getByTestId("new-session-first-prompt").props.value).toBe(RENDERED);
    await press(within(dialog).getByRole("button", { name: "Start" }));
    expect(created).toEqual([[{ provider: "claude_code" }, { structured: true, permissionMode: "auto", prompt: RENDERED }]]);
  });

  it("keeps what the user typed, sends it exactly, and sends none when it is cleared", async () => {
    const { created } = await afterNewWorktree(false);
    const dialog = screen.getByTestId("new-session-dialog");
    await press(within(dialog).getByRole("radio", { name: "claude_code" }));
    await act(async () => fireEvent.changeText(screen.getByTestId("new-session-first-prompt"), "  Only this\n"));
    await press(within(dialog).getByRole("radio", { name: "Terminal" }));
    expect(within(dialog).queryByTestId("new-session-first-prompt")).toBeNull();
    await press(within(dialog).getByRole("radio", { name: "claude_code" }));
    expect(screen.getByTestId("new-session-first-prompt").props.value).toBe("  Only this\n");
    await press(within(dialog).getByRole("button", { name: "Start" }));
    expect(created).toEqual([[{ provider: "claude_code" }, { structured: true, permissionMode: "auto", prompt: "  Only this\n" }]]);
  });

  it("sends no issue title once the branch named from the issue was changed", async () => {
    const mock = createMockApi();
    const titles: unknown[] = [];
    mock.api.orchestrator.renderPromptTemplate = async (_d, _p, _l, title) => {
      titles.push(title);
      return null;
    };
    const { view } = renderWithApi(
      <SnapshotProvider>
        <Sidebar />
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    await press(screen.getByRole("button", { name: "New worktree in project-11" }));
    const dialog = screen.getByTestId("new-worktree-dialog");
    await press(within(dialog).getByRole("radio", { name: "From a GitHub issue" }));
    await press(screen.getByRole("radio", { name: "#42 Login crashes on an empty password" }));
    await act(async () => fireEvent.changeText(screen.getByTestId("worktree-branch-name"), "spike"));
    await press(within(dialog).getByRole("button", { name: "Create" }));
    await act(async () => {});
    expect(titles).toEqual([undefined]);
  });

  it("keeps text typed before a late render arrives", async () => {
    let resolve: (text: string | null) => void = () => undefined;
    const { created } = await afterNewWorktree(true, () => new Promise((r) => (resolve = r)));
    const dialog = screen.getByTestId("new-session-dialog");
    await press(within(dialog).getByRole("radio", { name: "claude_code" }));
    await act(async () => fireEvent.changeText(screen.getByTestId("new-session-first-prompt"), "Mine"));
    await act(async () => resolve(RENDERED));
    expect(screen.getByTestId("new-session-first-prompt").props.value).toBe("Mine");
    await press(within(dialog).getByRole("button", { name: "Start" }));
    expect(created).toEqual([[{ provider: "claude_code" }, { structured: true, permissionMode: "auto", prompt: "Mine" }]]);
  });

  it("leaves the field empty when the render fails, and still starts", async () => {
    const { rendered, created } = await afterNewWorktree(true, () => Promise.reject(new Error("offline")));
    expect(rendered).toHaveLength(1);
    const dialog = screen.getByTestId("new-session-dialog");
    await press(within(dialog).getByRole("radio", { name: "claude_code" }));
    expect(screen.getByTestId("new-session-first-prompt").props.value).toBe("");
    await press(within(dialog).getByRole("button", { name: "Start" }));
    expect(created).toEqual([[{ provider: "claude_code" }, { structured: true, permissionMode: "auto" }]]);
  });

  it("starts a plain terminal with no prompt", async () => {
    const { created } = await afterNewWorktree();
    await press(within(screen.getByTestId("new-session-dialog")).getByRole("radio", { name: "Terminal" }));
    await press(within(screen.getByTestId("new-session-dialog")).getByRole("button", { name: "Start" }));
    expect(created).toEqual([["terminal"]]);
  });

  it("names the field in Polish", async () => {
    localeStore.getState().setLocale("pl");
    await afterNewWorktree();
    const dialog = screen.getByTestId("new-session-dialog");
    await press(within(dialog).getByRole("radio", { name: "claude_code" }));
    expect(within(dialog).getByLabelText("Pierwsze polecenie")).toBeTruthy();
    expect(within(dialog).getByText(/domyślnego szablonu polecenia/)).toBeTruthy();
  });
});
