// Waits until every daemon named in argv[4..] (default local-0 local-1) is listed online by the client API (#2317 FR-005), as the
// local-stack-session-probe reads it. Usage: node e2e-daemons-online.mjs <local-stack-signin.mjs> <api port> <timeout s> [names...]
const [signin, api, timeout, ...names] = process.argv.slice(2);
const { signIn, authFrame } = await import(signin);
const want = names.length ? names : ["local-0", "local-1"];
/** The names of the daemons list_daemons reports online, read as local-stack-session-probe.sh reads it. */
async function online() {
  const token = await signIn(api);
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(`ws://127.0.0.1:${api}/api/ws`);
    const timer = setTimeout(() => { ws.close(); reject(new Error("no answer to list_daemons")); }, 5000);
    ws.onopen = () => { ws.send(authFrame(token)); ws.send(JSON.stringify({ id: 1, type: "list_daemons" })); };
    ws.onerror = () => { clearTimeout(timer); reject(new Error(`cannot connect to ws://127.0.0.1:${api}/api/ws`)); };
    ws.onmessage = (m) => {
      const msg = JSON.parse(m.data);
      if (msg.id !== 1) return;
      clearTimeout(timer);
      ws.close();
      if (msg.type === "error") return reject(new Error(`list_daemons refused: ${msg.code}: ${msg.message}`));
      resolve(msg.rows.filter((d) => d.status === "online").map((d) => d.name ?? d.id));
    };
  });
}
const end = Date.now() + Number(timeout) * 1000;
let last = "";
while (Date.now() < end) {
  try {
    const names = await online();
    last = `online: ${names.join(", ") || "none"}`;
    if (want.every((n) => names.includes(n))) { console.log(`e2e-daemons-online: ${want.join(", ")} online`); process.exit(0); }
  } catch (e) { last = e.message; }
  await new Promise((r) => setTimeout(r, 2000));
}
console.error(`e2e-daemons-online: ${want.join(", ")} not all online in ${timeout} s (${last})`);
process.exit(1);
