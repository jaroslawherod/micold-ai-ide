// 2198 M1 (data-model *Sidebar reveal state*, *Picked worktree*; FR-002, FR-003): the module stores that
// outlive the home page's remount.
import { locationId, sessionId, type RowKey } from "@micold/protocol";
import { resetSidebarState, seenSessions, usePickedWorktree, useSidebarState } from "../../../../src/features/platform/sidebar/sidebarState";

const k = (s: string) => s as RowKey;
const state = () => useSidebarState.getState();
beforeEach(() => resetSidebarState());

it("reveals the open session's ancestors once per open id", () => {
  state().reveal(sessionId("s1"), [k("d/p"), k("d/p/w")]);
  expect([...state().opened]).toEqual([k("d/p"), k("d/p/w")]);
  expect(state().revealedSession).toBe("s1");
});

it("keeps a manual collapse of the revealed worktree until the reveal runs again for another session", () => {
  state().reveal(sessionId("s1"), [k("d/p/w")]);
  state().setOpen(k("d/p/w"), false);
  expect(state().closed.has(k("d/p/w"))).toBe(true);
  expect(state().opened.has(k("d/p/w"))).toBe(false);
  state().reveal(sessionId("s2"), [k("d/p/w")]);
  expect(state().closed.has(k("d/p/w"))).toBe(false);
  expect(state().opened.has(k("d/p/w"))).toBe(true);
});

it("leaves other worktrees' state alone when a session is revealed", () => {
  state().setOpen(k("d/p/other"), false);
  state().reveal(sessionId("s1"), [k("d/p/w")]);
  expect(state().closed.has(k("d/p/other"))).toBe(true);
});

it("forgets the reveal when no session is open, so the next open reveals again", () => {
  state().reveal(sessionId("s1"), [k("d/p/w")]);
  state().reveal(undefined);
  expect(state().revealedSession).toBeUndefined();
  expect(state().opened.has(k("d/p/w"))).toBe(true);
});

it("resets everything on sign-out", () => {
  state().reveal(sessionId("s1"), [k("d/p/w")]);
  state().setOpen(k("x"), false);
  usePickedWorktree.getState().pick(locationId("l1"));
  seenSessions.add(sessionId("s1"));
  resetSidebarState();
  expect(state().opened.size + state().closed.size).toBe(0);
  expect(state().revealedSession).toBeUndefined();
  expect(usePickedWorktree.getState().location).toBeUndefined();
  expect(seenSessions.size).toBe(0);
});
