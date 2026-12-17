// Test for scripts/local-stack-verify.mjs (#2657 T022, FR-021, FR-022): a stub client API (a function
// that answers requests) in place of the websocket. Run: node scripts/tests/local-stack-verify.test.mjs
import assert from "node:assert/strict";
import { verify } from "../local-stack-verify.mjs";

const ok = (what) => console.log(`ok    ${what}`);
const expected = {
  projects: [{ id: "p1", name: "one" }, { id: "p2", name: "two" }],
  registry: [{ identity: "github.com/o/r", name: "r" }],
  sessions: [{ id: "s1", daemon_id: "local-0", project_id: "p1" }, { id: "s2", daemon_id: "local-1", project_id: "p2" }],
  daemons: [{ id: "local-0", name: "local-0" }, { id: "local-1", name: "local-1" }],
};
const api = (over = {}) => async (req) => {
  const answers = {
    list_project_registry: { type: "project_registry", projects: [{ id: "p1", name: "one" }, { id: "p2", name: "two" }, { identity: "github.com/o/r", name: "r" }] },
    list_sessions: { type: "sessions", rows: [{ id: "s1" }, { session_id: "s2" }, { id: "s3" }] },
    list_daemons: { type: "daemons", rows: [{ id: "local-0", status: "online" }, { id: "local-1", name: "local-1", status: "online" }] },
  };
  return over[req.type] ?? answers[req.type];
};

assert.deepEqual(await verify(api(), expected, ["local-0", "local-1"]), []);
ok("equal lists and every carried daemon online: no problem (a session made since is allowed)");

let p = await verify(api({ list_project_registry: { type: "project_registry", projects: [{ id: "p1", name: "one" }, { id: "p2", name: "renamed" }] } }), expected, []);
assert.ok(p.some((x) => x.includes("project p2")), p.join("; "));
ok("a project with another name is reported");

p = await verify(api({ list_project_registry: { type: "project_registry", projects: [{ id: "p1", name: "one" }] } }), expected, []);
assert.ok(p.some((x) => x.includes("missing project p2")), p.join("; "));
ok("a missing project is reported");

p = await verify(api({ list_project_registry: { type: "project_registry", projects: [{ id: "p1", name: "one" }, { id: "p2", name: "two" }] } }), expected, []);
assert.ok(p.some((x) => x.includes("missing project github.com/o/r")), p.join("; "));
ok("a project_registry row of the old database lost in the new stack is reported");

p = await verify(api({ list_project_registry: { type: "project_registry", projects: [{ id: "p1", name: "one" }, { id: "p2", name: "two" }, { identity: "github.com/o/r", name: "x" }] } }), expected, []);
assert.ok(p.some((x) => x.includes("project github.com/o/r is named x")), p.join("; "));
ok("a project_registry row renamed in the new stack is reported");

p = await verify(api({ list_project_registry: { type: "project_registry", projects: [{ id: "p1", name: "one" }, { id: "p2", name: "two" }, { identity: "github.com/o/r", name: "r" }] } }), { ...expected, registry: [{ identity: "github.com/o/r", name: "" }] }, []);
assert.ok(!p.some((x) => x.includes("github.com/o/r")), p.join("; "));
ok("a project_registry row with an empty (derived) name passes whatever name the new stack shows");

p = await verify(api({ list_sessions: { type: "sessions", rows: [{ id: "s1" }] } }), expected, []);
assert.ok(p.some((x) => x.includes("missing session s2")), p.join("; "));
ok("a missing session is reported");

p = await verify(api({ list_daemons: { type: "daemons", rows: [{ id: "local-0", status: "online" }, { id: "local-1", status: "offline" }] } }), expected, ["local-0", "local-1"]);
assert.ok(p.some((x) => x.includes("daemon local-1 is not online")), p.join("; "));
ok("a carried daemon that is not online is reported");

p = await verify(api({ list_daemons: { type: "daemons", rows: [{ id: "local-0", status: "online" }] } }), expected, ["local-0"]);
assert.ok(p.some((x) => x.includes("missing daemon local-1")), p.join("; "));
ok("a daemon of the old database not listed is reported (offline is listed, so missing means lost)");

p = await verify(api({ list_sessions: { type: "error", code: "denied", message: "no" } }), expected, []);
assert.ok(p.some((x) => x.includes("list_sessions refused")), p.join("; "));
ok("a refused request is a problem, not a crash");
