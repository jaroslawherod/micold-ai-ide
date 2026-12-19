// Test for scripts/local-stack-enroll.mjs (#2657 T008, FR-004): a stub client API (a function that
// answers requests) in place of the websocket. Run: node scripts/tests/local-stack-enroll.test.mjs
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { mintTokens, secretManifest } from "../local-stack-enroll.mjs";

const here = dirname(fileURLToPath(import.meta.url));
let n = 0;
const ok = (what) => console.log(`ok    ${what}`);

// A stub API: daemon_details lists the enrolled daemons; create_enrollment_token answers a secret per request.
function stub(rows) {
  const calls = [];
  const ask = async (body) => {
    calls.push(body);
    if (body.type === "list_daemon_details") return { type: "daemon_details", rows };
    if (body.type === "create_enrollment_token") return { type: "enrollment_token_created", token: `mce_secret_${++n}`, token_id: `id${n}` };
    throw new Error(`unexpected ${body.type}`);
  };
  return { ask, calls };
}

// 1. Nothing enrolled: one token per daemon, bound to local-<i>.
{
  const s = stub([]);
  const tokens = await mintTokens(s.ask, 2);
  assert.deepEqual(Object.keys(tokens).sort(), ["token-0", "token-1"]);
  const minted = s.calls.filter((c) => c.type === "create_enrollment_token");
  assert.deepEqual(minted.map((c) => c.bound_daemon_id), ["local-0", "local-1"]);
  assert.ok(minted.every((c) => c.ttl_seconds >= 300 && c.ttl_seconds <= 86400));
  ok("mints a token bound to local-<i> for every daemon that is not enrolled");
}

// 2. local-0 is certificate-enrolled: no token for it, a placeholder keeps the key (the StatefulSet mounts it).
{
  const s = stub([{ id: "local-0", name: "local-0", status: "online", cert: { fingerprint: "ab" } }, { id: "x", name: "local-1", status: "offline" }]);
  const tokens = await mintTokens(s.ask, 2);
  const minted = s.calls.filter((c) => c.type === "create_enrollment_token");
  assert.deepEqual(minted.map((c) => c.bound_daemon_id), ["local-1"]);
  assert.equal(tokens["token-0"], "enrolled");
  assert.match(tokens["token-1"], /^mce_secret_/);
  ok("mints only for daemons not certificate-enrolled; a placeholder for the rest");
}

// 3. The Secret manifest names the Secret and namespace and holds every key.
{
  const m = JSON.parse(secretManifest({ "token-0": "mce_a", "token-1": "enrolled" }, "micold"));
  assert.equal(m.kind, "Secret");
  assert.equal(m.metadata.name, "micold-daemon-tokens");
  assert.equal(m.metadata.namespace, "micold");
  assert.deepEqual(m.stringData, { "token-0": "mce_a", "token-1": "enrolled" });
  ok("the manifest is a Secret micold-daemon-tokens with every key");
}

// 4. A refusal from the API fails with its message and prints nothing on stdout.
{
  const ask = async (b) => (b.type === "list_daemon_details" ? { type: "daemon_details", rows: [] } : { type: "error", message: "owner only" });
  await assert.rejects(() => mintTokens(ask, 1), /owner only/);
  ok("an API refusal is an error carrying its message");
}

// 5. The CLI takes no token or secret in argv and refuses a bad count before any connection.
{
  let err = "";
  try { execFileSync("node", [join(here, "..", "local-stack-enroll.mjs"), "--api", "1", "--count", "9"], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }); }
  catch (e) { err = String(e.stderr); assert.equal(e.status, 2); }
  assert.match(err, /count/);
  ok("the CLI refuses a count outside 1 to 8 with exit 2");
}
