// Sign-in for the local-stack probes (#1733): every request to /api/ws needs a token. `signIn(api)`
// mints a one-time local access link with MICOLD_LOCAL_LINK_CMD (a shell command printing the token
// alone; default scripts/local-stack/local-stack-link.sh, which makes it in the kind stack's orchestrator pod),
// redeems it at POST /auth/local of the forwarded API port and returns the access token. The
// socket's first frame is `authFrame(token)`.
import { execFileSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));

export const authFrame = (token) => JSON.stringify({ type: "auth", token });

export async function signIn(api) {
  const command = process.env.MICOLD_LOCAL_LINK_CMD || join(here, "local-stack-link.sh");
  let link;
  try { link = execFileSync("sh", ["-c", command], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim(); }
  catch (e) { throw new Error(`cannot make a local access link: ${String(e.stderr || e.message).trim().split("\n").pop()}`); }
  if (!link) throw new Error("cannot make a local access link: the command printed no token");
  const url = `http://127.0.0.1:${api}/auth/local`;
  let reply;
  try { reply = await fetch(url, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ token: link }) }); }
  catch { throw new Error(`cannot connect to ${url}`); }
  if (reply.status !== 200) throw new Error(`sign-in refused: POST ${url} answered ${reply.status}`);
  const token = (await reply.json()).access_token;
  if (!token) throw new Error("sign-in reply has no access_token");
  return token;
}
