// The sidebar's module stores (opened and closed rows, picked worktree, seen sessions) outlive a render:
// start every component test from none, as a fresh sign-in does (2198 M1).
const { resetSidebarState } = require("../../src/features/sidebar/sidebarState");

beforeEach(() => resetSidebarState());
