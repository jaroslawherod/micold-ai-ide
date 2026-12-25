// The sidebar's module stores (opened and closed rows, picked worktree, seen sessions) and the kept
// terminals (their list and the registry's xterm instances) outlive a render: start every component
// test from none, as a fresh sign-in does (2198 M1, M2).
const { resetSidebarState } = require("../../src/features/platform/sidebar/sidebarState");
const { resetKeptTerminals } = require("../../src/features/sessions/keptTerminals");

beforeEach(() => {
  resetSidebarState();
  resetKeptTerminals();
});
