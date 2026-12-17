// M1 mockups (#2381): writes layout-1.html, layout-2.html, layout-3.html and index.html.
// Three LAYOUTS (structure and information architecture) in ONE shared theme (theme A, chosen by the user:
// warm neutrals, muted green accent, soft radii, relaxed spacing). Layout is chosen first; theme is a separate choice.
// Static, self-contained. Usage: node specs/2381-ui-design-rules/mockups/build.mjs, then render.mjs for the PNGs.
// The content is invented sample data; nothing here is product code or a token proposal.
import { writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const FONT = `"Inter", system-ui, -apple-system, "Segoe UI", Roboto, sans-serif`;
const MONO = `ui-monospace, "SF Mono", Menlo, Consolas, monospace`;
const light = { bg: "#faf9f6", surface: "#ffffff", surface2: "#f2f0ea", border: "#e7e4dc", text: "#2b2925", muted: "#79746b", accent: "#4a6b60", accentInk: "#ffffff", accentSoft: "#e3ece8", ok: "#4a8a58", warn: "#a8741a", err: "#b0433a", errSoft: "#f8e7e4", addBg: "#e6f2e8", delBg: "#f8e6e3", scrim: "rgba(30,28,24,.38)", ann: "#c2255c" };
const dark = { bg: "#1d1c1a", surface: "#252421", surface2: "#2d2c28", border: "#3a3833", text: "#ece9e2", muted: "#9b968b", accent: "#8fb8a8", accentInk: "#14211c", accentSoft: "#2a3a34", ok: "#7ab887", warn: "#d4a24e", err: "#e0796f", errSoft: "#3b2724", addBg: "#243528", delBg: "#3a2622", scrim: "rgba(0,0,0,.55)", ann: "#c2255c" };

const layouts = [
  { id: "1", name: "Focus", idea: "One thing at a time: a slim tree, a centered readable conversation, details (changes, files) in a drawer on demand.", build: () => L1() },
  { id: "2", name: "Workbench", idea: "Everything in view: tree, conversation and a context panel side by side, a breadcrumb on top, a status bar below.", build: () => L2() },
  { id: "3", name: "Command-first", idea: "Almost no chrome: an icon rail, a switcher for daemon, project and worktree, full-width tabs for Chat, Changes, Files and Settings.", build: () => L3() },
];

const vars = (p) => Object.entries(p).map(([k, v]) => `--${k.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase())}:${v}`).join(";");
const css = `
*{box-sizing:border-box;margin:0}
body{font-family:${FONT};background:#888;color:#222;padding:24px}
.sheet{display:grid;grid-template-columns:repeat(2,1000px);gap:32px;justify-content:center}
.sheet>h1{grid-column:1/3;font:600 22px ${FONT};color:#fff}
.sheet>p.lead{grid-column:1/3;font:14px/1.5 ${FONT};color:#eee;max-width:1000px;margin-top:-20px}
.col>h2{font:600 15px ${FONT};color:#fff;margin:0 0 12px}
.cap{font:12px ${FONT};color:#f2f2f2;margin:18px 0 6px}
.board{width:1000px;height:600px;overflow:hidden;position:relative;border-radius:6px;--u:5px;--fs:14px;--fs-s:12.5px;--r-s:6px;--r-m:10px;--r-l:16px;--row:30px;--shadow:0 8px 28px rgba(0,0,0,.14)}
.board[data-theme=light]{${vars(light)}}
.board[data-theme=dark]{${vars(dark)}}
.app{width:100%;height:100%;display:flex;background:var(--bg);color:var(--text);font:var(--fs)/1.45 ${FONT};position:relative}
.col1{flex-direction:column}
.mono{font-family:${MONO}}.muted{color:var(--muted)}.sm{font-size:var(--fs-s)}.b{font-weight:600}.spacer{flex:1}
.reg{position:relative;outline:1.5px dashed var(--ann);outline-offset:-1.5px;min-width:0;min-height:0}
.reg>.tag{position:absolute;right:6px;top:4px;z-index:6;background:var(--ann);color:#fff;font:600 10px ${FONT};padding:1px 6px;border-radius:3px;white-space:nowrap}
.pad{padding:calc(var(--u)*3)}
.hdr{height:calc(var(--u)*9);flex:none;display:flex;align-items:center;gap:calc(var(--u)*2);padding:0 calc(var(--u)*4);border-bottom:1px solid var(--border)}
.title{font-weight:600}
.btn{display:inline-flex;align-items:center;justify-content:center;gap:var(--u);height:calc(var(--u)*6);padding:0 calc(var(--u)*2.5);border-radius:var(--r-m);border:1px solid transparent;font-size:var(--fs-s);font-weight:500;white-space:nowrap}
.btn.primary{background:var(--accent);color:var(--accent-ink)}.btn.outline{border-color:var(--border);background:var(--surface)}.btn.text{color:var(--accent)}.btn.danger{background:var(--err);color:#fff}
.pill{display:inline-flex;align-items:center;gap:4px;height:calc(var(--u)*4.4);padding:0 calc(var(--u)*1.8);border-radius:999px;background:var(--surface2);font-size:var(--fs-s);color:var(--muted);border:1px solid var(--border);white-space:nowrap}
.pill.ok{color:var(--ok)}.pill.warn{color:var(--warn)}.pill.err{color:var(--err);background:var(--err-soft)}
.dot{width:7px;height:7px;border-radius:50%;background:var(--muted);flex:none}.dot.ok{background:var(--ok)}.dot.warn{background:var(--warn)}.dot.err{background:var(--err)}
.reg.tb>.tag{top:auto;bottom:2px}
.tree{padding-top:calc(var(--u)*6)!important;background:var(--surface2);border-right:1px solid var(--border);padding:calc(var(--u)*2);display:flex;flex-direction:column;gap:2px;flex:none;overflow:hidden}
.lv{display:flex;align-items:center;gap:var(--u);height:calc(var(--row) - 3px);padding:0 calc(var(--u)*1.5);border-radius:var(--r-s);white-space:nowrap;overflow:hidden}
.lv .k{flex:none;width:calc(var(--u)*3.6);height:calc(var(--u)*3.6);border-radius:var(--r-s);display:inline-flex;align-items:center;justify-content:center;font:700 9px ${FONT};background:var(--muted);color:var(--accent-ink)}
.lv.d{font-size:var(--fs-s);font-weight:700;letter-spacing:.04em;text-transform:uppercase;color:var(--muted);margin-top:var(--u)}.lv.d .k{background:var(--text);color:var(--bg)}
.lv.p{font-weight:600;padding-left:calc(var(--u)*2.5)}.lv.p .k{background:var(--accent)}
.lv.w{padding-left:calc(var(--u)*6);font-family:${MONO};font-size:var(--fs-s)}.lv.w .k{background:transparent;color:var(--muted);border:1px solid var(--muted)}
.lv.s{padding-left:calc(var(--u)*10);font-size:var(--fs-s)}
.lv.sel{background:var(--accent-soft)}
.lv .dot{margin-left:auto}.lv .tag2{margin-left:auto;font:500 10px ${FONT};text-transform:none;letter-spacing:0;color:var(--ok)}
.legend{margin-top:auto;font-size:10.5px;color:var(--muted);padding:var(--u)}
.item{height:calc(var(--row) - 2px);display:flex;align-items:center;gap:calc(var(--u)*1.5);padding:0 calc(var(--u)*2);border-radius:var(--r-s);white-space:nowrap}.item.sel{background:var(--accent-soft);font-weight:500}
.list{display:flex;flex-direction:column;border:1px solid var(--border);border-radius:var(--r-m);background:var(--surface);overflow:hidden}
.list .row{display:flex;align-items:center;gap:calc(var(--u)*2.5);padding:calc(var(--u)*2) calc(var(--u)*3);border-bottom:1px solid var(--border)}.list .row:last-child{border:0}
.sec{font-size:var(--fs-s);font-weight:600;color:var(--muted);letter-spacing:.04em;text-transform:uppercase;margin:calc(var(--u)*2) 0 var(--u)}
.conv{width:100%;max-width:600px;margin:0 auto;display:flex;flex-direction:column;gap:calc(var(--u)*3);padding:calc(var(--u)*4) calc(var(--u)*3)}
.conv.full{max-width:none;padding:calc(var(--u)*4) calc(var(--u)*6)}
.umsg{align-self:flex-end;background:var(--surface2);border-radius:var(--r-l);padding:calc(var(--u)*2) calc(var(--u)*3);max-width:80%}
.tool{border:1px solid var(--border);border-radius:var(--r-m);background:var(--surface);overflow:hidden}
.tool .hd{display:flex;align-items:center;gap:calc(var(--u)*2);padding:0 calc(var(--u)*2.5);height:calc(var(--u)*7);font-size:var(--fs-s)}
.tool .bd{padding:calc(var(--u)*2) calc(var(--u)*2.5);font:var(--fs-s)/1.5 ${MONO};border-top:1px solid var(--border);background:var(--surface2)}
.tool.fail{border-color:var(--err)}
.composer{margin:0 auto calc(var(--u)*3);width:calc(100% - var(--u)*6);max-width:600px;border:1px solid var(--border);border-radius:var(--r-l);background:var(--surface);padding:calc(var(--u)*2.5) calc(var(--u)*3);display:flex;flex-direction:column;gap:calc(var(--u)*2);box-shadow:var(--shadow);position:relative;flex:none}
.composer.full{max-width:none;width:calc(100% - var(--u)*12)}
.composer .ph{color:var(--muted)}.composer .row{display:flex;align-items:center;gap:calc(var(--u)*2);flex-wrap:wrap}
.chip{display:inline-flex;align-items:center;gap:var(--u);height:calc(var(--u)*6);padding:0 calc(var(--u)*2.25);border:1px solid var(--border);border-radius:var(--r-m);background:var(--surface);font-size:var(--fs-s);white-space:nowrap}.chip .c{color:var(--muted)}
.chip.send{background:var(--accent);color:var(--accent-ink);border-color:transparent;width:calc(var(--u)*6);justify-content:center;padding:0}
.menu{position:absolute;background:var(--surface);border:1px solid var(--border);border-radius:var(--r-m);box-shadow:var(--shadow);padding:var(--u);min-width:170px;z-index:7}
.card{background:var(--surface);border:1px solid var(--border);border-radius:var(--r-l);padding:calc(var(--u)*3)}
.card h3{font-size:var(--fs-s);text-transform:uppercase;letter-spacing:.04em;color:var(--muted);margin-bottom:var(--u)}
.srow{display:flex;align-items:center;justify-content:space-between;gap:calc(var(--u)*4);padding:calc(var(--u)*2) 0;border-bottom:1px solid var(--border)}.card .srow:last-child{border:0}
.input{height:calc(var(--u)*7);border:1px solid var(--border);border-radius:var(--r-m);padding:0 calc(var(--u)*2.5);display:flex;align-items:center;background:var(--surface);min-width:120px}
.seg{display:inline-flex;border:1px solid var(--border);border-radius:var(--r-m);overflow:hidden}.seg span{padding:0 calc(var(--u)*2.5);height:calc(var(--u)*6);display:flex;align-items:center;font-size:var(--fs-s)}.seg span.on{background:var(--accent-soft);font-weight:500}
.toggle{width:34px;height:18px;border-radius:99px;background:var(--accent);position:relative;flex:none}.toggle:after{content:"";position:absolute;right:2px;top:2px;width:14px;height:14px;border-radius:50%;background:var(--accent-ink)}.toggle.off{background:var(--border)}.toggle.off:after{right:auto;left:2px;background:var(--surface)}
.g2{display:grid;grid-template-columns:repeat(2,1fr);gap:calc(var(--u)*3);align-content:start}.g3{display:grid;grid-template-columns:repeat(3,1fr);gap:calc(var(--u)*3);align-content:start}
.scrim{position:absolute;inset:0;background:var(--scrim);z-index:8;display:flex;align-items:center;justify-content:center}
.dialog{width:400px;background:var(--surface);border:1px solid var(--border);border-radius:var(--r-l);box-shadow:var(--shadow);padding:calc(var(--u)*5);display:flex;flex-direction:column;gap:calc(var(--u)*3.5)}
.dialog h3{font-size:calc(var(--fs)*1.2)}.field{display:flex;flex-direction:column;gap:var(--u)}.actions{display:flex;justify-content:flex-end;gap:calc(var(--u)*2)}
.banner{display:flex;align-items:center;gap:calc(var(--u)*2.5);padding:calc(var(--u)*2) calc(var(--u)*4);background:var(--err-soft);color:var(--err);border-bottom:1px solid var(--border);flex:none}
.center{flex:1;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:calc(var(--u)*3);text-align:center;padding:calc(var(--u)*6)}
.glyph{width:calc(var(--u)*14);height:calc(var(--u)*14);border-radius:var(--r-l);background:var(--surface2);border:1px solid var(--border);display:flex;align-items:center;justify-content:center;color:var(--muted);font-size:24px}
.files{display:flex;flex-direction:column;gap:2px;padding:calc(var(--u)*2)}
.diff{font:var(--fs-s)/1.6 ${MONO};overflow:hidden;flex:1}.diff div{padding:0 calc(var(--u)*3);white-space:pre}.diff .add{background:var(--add-bg)}.diff .del{background:var(--del-bg)}.diff .hunk{color:var(--muted);background:var(--surface2)}
.rail{width:48px;flex:none;background:var(--surface2);border-right:1px solid var(--border);display:flex;flex-direction:column;align-items:center;gap:var(--u);padding:calc(var(--u)*2) 0}
.rail .ic{width:34px;height:34px;border-radius:var(--r-m);display:flex;align-items:center;justify-content:center;color:var(--muted);font-size:16px}.rail .ic.on{background:var(--accent-soft);color:var(--text)}
.tabs{display:flex;gap:calc(var(--u)*4);padding:0 calc(var(--u)*4);border-bottom:1px solid var(--border);flex:none}
.tabs span{padding:calc(var(--u)*2.2) 0;color:var(--muted);border-bottom:2px solid transparent}.tabs span.on{color:var(--text);border-color:var(--accent);font-weight:600}
.switch{display:flex;align-items:center;gap:var(--u);height:calc(var(--u)*6.5);padding:0 calc(var(--u)*2.5);border:1px solid var(--border);border-radius:var(--r-m);background:var(--surface)}
.status{height:22px;flex:none;border-top:1px solid var(--border);display:flex;align-items:center;gap:calc(var(--u)*4);padding:0 calc(var(--u)*3);font-size:11px;color:var(--muted);background:var(--surface2)}
.status.bad{background:var(--err);color:#fff}
.crumb{display:flex;align-items:center;gap:var(--u)}.crumb .k{width:calc(var(--u)*3.6);height:calc(var(--u)*3.6);border-radius:var(--r-s);display:inline-flex;align-items:center;justify-content:center;font:700 9px ${FONT};color:var(--accent-ink);background:var(--muted)}
.crumb .k.d{background:var(--text);color:var(--bg)}.crumb .k.p{background:var(--accent)}.crumb .k.w{background:transparent;color:var(--muted);border:1px solid var(--muted)}
`;

const dot = (c = "") => `<span class="dot ${c}"></span>`;
const reg = (tag, inner, style = "", cls = "") => `<div class="reg ${cls}" style="${style}"><span class="tag">${tag}</span>${inner}</div>`;
const lv = (c, k, label, extra = "", sel = false) => `<div class="lv ${c}${sel ? " sel" : ""}"><span class="k">${k}</span>${label}${extra}</div>`;
const sess = (label, st, sel) => `<div class="lv s${sel ? " sel" : ""}">${label}${dot(st)}</div>`;
const tree = (sel = "login") => `
  ${lv("d", "D", "workstation", `<span class="tag2">online</span>`)}
  ${lv("p", "P", "atlas-api")}
  ${lv("w", "W", "main", dot("ok"))}${sess("Add retry to client", "ok", sel === "retry")}
  ${lv("w", "W", "feature-login", dot("warn"))}${sess("Login form review", "warn", sel === "login")}
  ${lv("w", "W", "fix-paging", dot())}${sess("Paging bug", "", sel === "paging")}
  ${lv("p", "P", "docs-site")}
  ${lv("d", "D", "build-box", `<span class="tag2" style="color:var(--muted)">offline</span>`)}
  <div class="legend">D daemon · P project · W worktree · rows under W are sessions</div>`;
const crumb = (last = "feature-login") => `<div class="crumb"><span class="k d">D</span>workstation <span class="muted">›</span> <span class="k p">P</span>atlas-api <span class="muted">›</span> <span class="k w">W</span><span class="mono sm">${last}</span></div>`;
const chips = (menu) => `<div class="row"><span class="chip"><span class="c">Model</span> Sonnet ▾</span><span class="chip"><span class="c">Mode</span> Plan ▾</span><span class="chip"><span class="c">Effort</span> Medium ▾</span><span class="chip">Attach</span><span class="spacer"></span><span class="muted sm">Enter to send</span><span class="chip send">↑</span></div>`;
const composer = (menu = false, full = false) => reg("Composer: one control row", `<div class="ph">Ask the agent to work on feature-login</div>${chips()}${menu ? `<div class="menu" style="left:12px;bottom:78px">${["Sonnet", "Opus", "Haiku"].map((t, i) => `<div class="item ${i === 0 ? "sel" : ""}">${t}</div>`).join("")}</div>` : ""}`, "", `composer${full ? " full" : ""}`);
const trow = (name, path, meta, st = "ok") => `<div class="tool"><div class="hd">▸ ${dot(st)}<b>${name}</b><span class="mono muted">${path}</span><span class="spacer"></span>${meta}</div></div>`;
const editCard = `<div class="tool"><div class="hd">▾ ${dot("ok")}<b>Edit</b><span class="mono muted">src/login/Form.tsx</span><span class="spacer"></span><span class="pill ok">+6 -1</span></div><div class="bd"><div style="background:var(--del-bg)">- if (!email) return;</div><div style="background:var(--add-bg)">+ if (!isEmail(email)) {</div><div style="background:var(--add-bg)">+   setError(t("login.emailInvalid"));</div><div style="background:var(--add-bg)">+ }</div></div></div>`;
const failCard = (open) => `<div class="tool fail"><div class="hd">${open ? "▾" : "▸"} ${dot("err")}<b>Bash</b><span class="mono muted">pnpm test login</span><span class="spacer"></span><span class="pill err">exit 1</span></div>${open ? `<div class="bd">FAIL src/login/Form.test.tsx<br>  ✕ rejects an empty password (12 ms)<br>Expected: "Enter a password"<br>Received: undefined</div>` : ""}</div>`;
const transcript = (open = false) => `<div class="umsg">Add validation to the login form and show the error under the field.</div>
  <div style="display:flex;flex-direction:column;gap:calc(var(--u)*2)">I'll read the form first, then add the check. Tool calls are folded; open one to see its output.
  ${trow("Read", "src/login/Form.tsx", `<span class="muted">48 lines</span>`)}${open ? editCard : trow("Edit", "src/login/Form.tsx", `<span class="pill ok">+6 -1</span>`)}${failCard(false)}</div>`;
const filesList = (w = "") => `<div class="files" style="${w}">${[["M", "Form.tsx", "+6 -1", 1], ["M", "api.ts", "+2 -0", 0], ["A", "validate.ts", "+14", 0]].map(([k, f, n, s]) => `<div class="item ${s ? "sel" : ""} sm"><span class="muted mono">${k}</span><span class="mono">${f}</span><span class="spacer"></span><span class="muted">${n}</span></div>`).join("")}</div>`;
const diffBlock = `<div class="diff"><div class="hunk">@@ -12,7 +12,10 @@ export function LoginForm()</div><div> const [email, setEmail] = useState("");</div><div class="del">-  if (!email) return;</div><div class="add">+  if (!isEmail(email)) {</div><div class="add">+    setError(t("login.emailInvalid"));</div><div class="add">+    return;</div><div class="add">+  }</div><div> await signIn(email, password);</div></div>`;
const overviewRows = `
  <div class="sec" style="margin-top:0">Needs you</div>
  <div class="list"><div class="row">${dot("warn")}<b>Login form review</b><span class="mono muted sm">feature-login</span><span class="spacer"></span><span class="pill warn">Waiting for you</span><span class="muted sm">2 min</span></div></div>
  <div class="sec">Running</div>
  <div class="list"><div class="row">${dot("ok")}<b>Add retry to client</b><span class="mono muted sm">main</span><span class="spacer"></span><span class="pill ok">Running</span><span class="muted sm">now</span></div>
  <div class="row">${dot("ok")}<b>Docs search index</b><span class="mono muted sm">docs-site</span><span class="spacer"></span><span class="pill ok">Running</span><span class="muted sm">now</span></div></div>
  <div class="sec">Idle</div>
  <div class="list"><div class="row">${dot()}<b>Paging bug</b><span class="mono muted sm">fix-paging</span><span class="spacer"></span><span class="pill">Idle</span><span class="muted sm">1 h</span></div></div>`;
const settingsCards = (names) => {
  const all = {
    Appearance: `<div class="srow"><span>Theme</span><div class="seg"><span>System</span><span class="on">Light</span><span>Dark</span></div></div><div class="srow"><span>Language</span><div class="input">English</div></div>`,
    Transcript: `<div class="srow"><span>Fold tool output</span><div class="toggle"></div></div><div class="srow"><span>Show raw events</span><div class="toggle off"></div></div>`,
    Daemons: `<div class="srow"><div>workstation<div class="muted sm mono">127.0.0.1:7421</div></div><span class="pill ok">online</span></div><div class="srow"><div>build-box<div class="muted sm mono">10.0.0.8:7421</div></div><span class="pill">offline</span></div>`,
    Projects: `<div class="srow"><div>atlas-api<div class="muted sm">3 worktrees</div></div><span class="btn outline">Setup</span></div><div class="srow"><div>docs-site<div class="muted sm">1 worktree</div></div><span class="btn outline">Setup</span></div>`,
    Tokens: `<div class="srow"><div>CI token<div class="muted sm">Created 3 d ago</div></div><span class="btn outline">Revoke</span></div><div class="srow"><div>Laptop<div class="muted sm">Created 2 w ago</div></div><span class="btn outline">Revoke</span></div>`,
    Integrations: `<div class="srow"><span>GitHub</span><span class="pill ok">connected</span></div><div class="srow"><span>Google</span><span class="btn outline">Connect</span></div>`,
    Account: `<div class="srow"><div>jaroslaw<div class="muted sm">GitHub sign-in</div></div><span class="btn outline">Sign out</span></div>`,
  };
  return names.map((n) => `<div class="card"><h3>${n}</h3>${all[n]}</div>`).join("");
};
const newSessionFields = `<div class="field"><span class="sm muted">Worktree</span><div class="input">feature-login</div></div><div class="field"><span class="sm muted">Agent</span><div class="seg" style="align-self:flex-start"><span class="on">Claude</span><span>Codex</span></div></div>`;

// ---------- L1 Focus ----------
function L1() {
  const side = (sel) => reg("1 Tree: where you are", tree(sel), "width:216px", "tree");
  const head = (title, extra = "") => `<div class="hdr"><span class="title">${title}</span><span class="spacer"></span>${extra}<span class="btn outline">⋯</span></div>`;
  const mainCol = (inner, cls = "") => `<div style="flex:1;display:flex;flex-direction:column;min-width:0" class="${cls}">${inner}</div>`;
  const conv = (open = false, bannerHtml = "") => `${bannerHtml}${head("Login form review", `<span class="pill warn">Waiting for you</span><span class="btn outline">Changes +6 -1</span>`)}${reg("2 Conversation: read and decide", `<div class="conv">${transcript(open)}</div>`, "flex:1;overflow:hidden")}${composer()}`;
  return {
    shell: [`${side("login")}${mainCol(`${head("Overview", `<span class="btn primary">New session</span>`)}${reg("2 Sessions: what needs you first", `<div class="conv">${overviewRows}</div>`, "flex:1;overflow:hidden")}`)}`],
    transcript: [`${side("login")}${mainCol(conv())}`],
    composer: [`${side("login")}${mainCol(conv().replace(composer(), composer(true)))}`],
    changes: [`${side("login")}${mainCol(`${head("Login form review", `<span class="btn outline">Changes +6 -1</span>`)}${reg("2 Conversation", `<div class="conv" style="max-width:none">${transcript(false)}</div>`, "flex:1;overflow:hidden")}`)}${reg("3 Drawer: changes, opens on demand", `<div class="hdr" style="padding:0 calc(var(--u)*3)"><span class="title">Changes</span><span class="pill">3 files</span><span class="spacer"></span><span class="muted">✕</span></div>${filesList()}<div style="border-top:1px solid var(--border);flex:1;display:flex">${diffBlock}</div>`, "width:400px;border-left:1px solid var(--border);display:flex;flex-direction:column;background:var(--surface)")}`],
    settings: [`${mainCol(`${head("Settings", `<span class="btn text">← Back</span>`)}<div class="tabs" style="gap:calc(var(--u)*3)"><span>Account</span><span class="on">Appearance</span><span>Projects</span><span>Daemons</span><span>Integrations</span><span>Tokens</span></div>${reg("Sections as cards, three columns across the full width", `<div class="g3 pad" style="padding:calc(var(--u)*4)">${settingsCards(["Appearance", "Transcript", "Daemons", "Projects", "Tokens", "Integrations"])}</div>`, "flex:1;overflow:hidden")}`)}`],
    dialog: [`${side("login")}${mainCol(conv())}<div class="scrim"><div class="dialog"><h3>New session</h3>${newSessionFields}<div class="actions"><span class="btn text">Cancel</span><span class="btn primary">Start</span></div></div></div>`],
    empty: [`${side("")}${mainCol(`${head("Overview", `<span class="btn primary">New session</span>`)}<div class="center"><div class="glyph">◌</div><h3>No sessions yet</h3><div class="muted" style="max-width:340px">Pick a worktree in the tree, then start a session. Waiting sessions show here first.</div><span class="btn primary">New session</span></div>`)}`],
    error: [`${side("login")}${mainCol(conv(true, `<div class="banner"><b>Connection lost.</b> Reconnecting to workstation in 4 s.<span class="spacer"></span><span class="btn outline">Retry now</span></div>`).replace(failCard(false), failCard(true)))}`],
  };
}

// ---------- L2 Workbench ----------
function L2() {
  const bar = (right = `<span class="switch muted sm">Go to… Ctrl+K</span>`) => reg("A Where you are", `<div class="hdr" style="height:36px;border:0;background:var(--surface2);border-bottom:1px solid var(--border)">${crumb()}<span class="pill warn">Waiting for you</span><span class="spacer"></span>${right}</div>`, "flex:none", "tb");
  const status = (bad) => `<div class="status ${bad ? "bad" : ""}">${bad ? "● workstation: connection lost, retrying" : "● Connected"}<span>Daemons online 1 of 2</span><span>Sessions 3</span><span class="spacer"></span><span>Needs you: 1</span></div>`;
  const tr = reg("B Tree", tree("login"), "width:210px", "tree");
  const ctx = (w = 280, inner) => reg("C Context: changes, files, details", `<div class="tabs" style="gap:calc(var(--u)*3)"><span class="on">Changes</span><span>Files</span><span>Details</span></div>${inner ?? `${filesList()}<div style="border-top:1px solid var(--border);flex:1;display:flex">${diffBlock}</div>`}`, `width:${w}px;border-left:1px solid var(--border);background:var(--surface);display:flex;flex-direction:column`);
  const center = (inner, composerHtml = composer(false, true)) => reg("D Conversation: read and decide", `<div class="conv full" style="max-width:none;padding:calc(var(--u)*3) calc(var(--u)*4)">${inner}</div>`, "flex:1;overflow:hidden") + composerHtml;
  const frame = (mid, right = "", bad = false, barRight) => `<div class="col1" style="display:flex;flex:1;min-width:0;flex-direction:column;height:100%">${bar(barRight)}<div style="display:flex;flex:1;min-height:0">${mid}${right}</div>${status(bad)}</div>`;
  const convCol = (inner, comp) => `<div style="flex:1;display:flex;flex-direction:column;min-width:0">${center(inner, comp)}</div>`;
  return {
    shell: [frame(`${tr}<div style="flex:1;display:flex;flex-direction:column;min-width:0">${reg("D Sessions: what needs you first", `<div class="conv full" style="max-width:none">${overviewRows}</div>`, "flex:1;overflow:hidden")}</div>`, ctx(280, `<div class="pad"><div class="sec" style="margin-top:0">Activity</div><div class="sm" style="display:flex;flex-direction:column;gap:10px"><div>${dot("warn")} Login form review asked a question</div><div>${dot("ok")} Add retry to client edited 3 files</div><div>${dot("ok")} Docs search index started</div></div></div>`).replace("Changes", "Activity"))],
    transcript: [frame(`${tr}${convCol(transcript(false))}${ctx()}`)],
    composer: [frame(`${tr}${convCol(transcript(false), composer(true, true))}${ctx()}`)],
    changes: [frame(`${tr}${convCol(transcript(false))}${ctx(470)}`)],
    settings: [`<div class="col1" style="display:flex;flex:1;flex-direction:column;min-width:0">${bar(`<span class="muted sm">Settings</span>`)}<div style="display:flex;flex:1;min-height:0">${reg("B Sections", `<div class="files">${["Account", "Appearance", "Projects", "Daemons", "Integrations", "Tokens"].map((t, i) => `<div class="item ${i === 1 ? "sel" : ""}">${t}</div>`).join("")}</div>`, "width:200px;background:var(--surface2);border-right:1px solid var(--border)")}${reg("D Settings for the selected section, two columns", `<div class="g2" style="padding:calc(var(--u)*4)">${settingsCards(["Appearance", "Transcript", "Daemons", "Tokens"])}</div>`, "flex:1;overflow:hidden")}${reg("C What this section does", `<div class="pad"><div class="sec" style="margin-top:0">About</div><div class="sm muted">Appearance changes how the client looks on this device only. Saved at once.</div></div>`, "width:240px;border-left:1px solid var(--border);background:var(--surface)")}</div>${status(false)}</div>`],
    dialog: [frame(`${tr}${convCol(transcript(false))}${ctx()}`) + `<div class="scrim" style="justify-content:flex-end;align-items:stretch"><div class="reg" style="width:340px;background:var(--surface);border-left:1px solid var(--border);padding:calc(var(--u)*5);display:flex;flex-direction:column;gap:calc(var(--u)*3.5)"><span class="tag">Slide-over panel: keeps the page visible</span><h3>New session</h3>${newSessionFields}<div class="spacer"></div><div class="actions"><span class="btn text">Cancel</span><span class="btn primary">Start</span></div></div></div>`],
    empty: [frame(`${reg("B Tree: pick a worktree", `<div class="pad muted sm" style="margin-top:20px">No daemons connected. Add one in Settings.</div>`, "width:210px;background:var(--surface2);border-right:1px solid var(--border)")}${reg("D Conversation: starts here", `<div class="center"><div class="glyph">◌</div><b>No session open</b><div class="muted sm" style="max-width:260px">Select a worktree, then New session.</div></div>`, "flex:1")}${reg("C Context: fills in when a session opens", `<div class="center muted sm">Nothing to show yet</div>`, "width:280px;border-left:1px solid var(--border);background:var(--surface)")}`)],
    error: [frame(`${tr}${convCol(`<div class="umsg">Run the tests.</div>${failCard(true)}`)}${ctx(280, `<div class="pad"><div class="sec" style="margin-top:0">Problems (2)</div><div class="sm" style="display:flex;flex-direction:column;gap:10px"><div>${dot("err")} pnpm test login failed (exit 1)</div><div>${dot("err")} workstation: connection lost</div></div></div>`).replace("Changes", "Problems")}`, "", true)],
  };
}

// ---------- L3 Command-first ----------
function L3() {
  const rail = `<div class="rail"><div class="ic on">⌂</div><div class="ic">▤</div><div class="ic">◷</div><div class="spacer"></div><div class="ic">⚙</div></div>`;
  const top = (tab = "Chat", badge = "") => reg("A Switcher: go to any daemon, project, worktree or session", `<div class="hdr" style="height:44px"><span class="switch">${crumb()}<span class="muted">▾</span></span><span class="spacer"></span><span class="switch muted sm">Search or command  Ctrl+K</span><span class="pill warn">Needs you 1</span></div>`, "flex:none", "tb") + reg("B Sections: tabs", `<div class="tabs">${["Chat", "Changes", "Files", "Settings"].map((t) => `<span class="${t === tab ? "on" : ""}">${t}${t === "Changes" ? ` <span class="pill">2</span>` : ""}</span>`).join("")}${badge}</div>`, "flex:none", "tb");
  const frame = (tab, inner, bannerHtml = "") => `${rail}<div style="flex:1;display:flex;flex-direction:column;min-width:0">${bannerHtml}${top(tab)}${inner}</div>`;
  const chat = (inner, comp = composer(false, true)) => reg("C Chat: full width", `<div class="conv full" style="padding:calc(var(--u)*4) calc(var(--u)*8)">${inner}</div>`, "flex:1;overflow:hidden") + comp;
  const sw = (open) => `<div class="menu" style="left:70px;top:46px;width:360px;z-index:9;padding:calc(var(--u)*2)"><div class="input" style="margin-bottom:6px;min-width:0">Filter…</div>${tree("login").replace(/<div class="legend">.*?<\/div>/, "")}</div>`;
  return {
    shell: [frame("Chat", reg("C Overview: what needs you first", `<div class="conv" style="max-width:760px">${overviewRows}</div>`, "flex:1;overflow:hidden")).replace(">Chat<", ">Overview<") + sw()],
    transcript: [frame("Chat", chat(transcript(false)))],
    composer: [frame("Chat", chat(transcript(false), composer(true, true)))],
    changes: [frame("Changes", reg("C Changes: files left, diff right", `<div style="display:flex;height:100%"><div style="width:240px;border-right:1px solid var(--border)">${filesList()}</div>${diffBlock}</div>`, "flex:1;overflow:hidden"))],
    settings: [frame("Settings", reg("C Settings: wide, one labelled section per row", `<div style="padding:calc(var(--u)*4) calc(var(--u)*8);display:flex;flex-direction:column;gap:calc(var(--u)*4)">${[["Appearance", "How the client looks on this device.", `<div class="seg"><span>System</span><span class="on">Light</span><span>Dark</span></div><div class="input">English</div>`], ["Transcript", "What the conversation shows.", `<span class="sm">Fold tool output</span><div class="toggle"></div><span class="sm">Raw events</span><div class="toggle off"></div>`], ["Daemons", "Machines that run sessions.", `<span>workstation</span><span class="pill ok">online</span><span>build-box</span><span class="pill">offline</span>`], ["Tokens", "Access for CI and other clients.", `<span>CI token</span><span class="btn outline">Revoke</span><span>Laptop</span><span class="btn outline">Revoke</span>`]].map(([t, d, c]) => `<div style="display:grid;grid-template-columns:260px 1fr;gap:calc(var(--u)*6);padding-bottom:calc(var(--u)*4);border-bottom:1px solid var(--border)"><div><div class="b">${t}</div><div class="muted sm">${d}</div></div><div style="display:flex;gap:calc(var(--u)*4);align-items:center;flex-wrap:wrap">${c}</div></div>`).join("")}</div>`, "flex:1;overflow:hidden")),
    ],
    dialog: [frame("Chat", chat(transcript(false))) + `<div class="scrim" style="align-items:flex-start;padding-top:70px"><div class="dialog reg" style="width:520px;padding:calc(var(--u)*3)"><span class="tag">Palette: type to start</span><div class="input">New session in…</div>${[["feature-login", "worktree · atlas-api"], ["main", "worktree · atlas-api"], ["fix-paging", "worktree · atlas-api"]].map(([a, b], i) => `<div class="item ${i === 0 ? "sel" : ""}"><span class="mono">${a}</span><span class="muted sm">${b}</span></div>`).join("")}<div class="muted sm">Enter to choose · Esc to close</div></div></div>`],
    empty: [frame("Chat", reg("C Chat: starts with a prompt", `<div class="center"><div class="glyph">◌</div><h3>Where to?</h3><div class="muted sm">Press Ctrl+K to pick a worktree, or start from a recent one.</div><div style="display:flex;gap:10px"><span class="btn outline">feature-login</span><span class="btn outline">main</span></div></div>`, "flex:1"))],
    error: [frame("Chat", chat(`<div class="umsg">Run the tests.</div>${failCard(true)}`), `<div class="banner"><b>Connection lost.</b> Reconnecting in 4 s.<span class="spacer"></span><span class="btn outline">Retry now</span></div>`)],
  };
}

const names = { shell: "Shell: sidebar or switcher, and the session overview", transcript: "Transcript with tool cards", composer: "Composer with a menu open", changes: "Changes and diff", settings: "Settings (full width)", dialog: "Dialog: new session", empty: "Empty state", error: "Error state" };
const page = (l) => {
  const b = l.build();
  const col = (theme) => `<div class="col"><h2>${theme === "light" ? "Light" : "Dark"}</h2>${Object.keys(names).map((k) => `<div class="cap">${names[k]}</div><div class="board" data-theme="${theme}" id="${k}-${theme}"><div class="app">${b[k][0]}</div></div>`).join("")}</div>`;
  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Layout ${l.id}: ${l.name} (#2381 mockup)</title><style>${css}</style></head><body><div class="sheet"><h1>Layout L${l.id}: ${l.name}</h1><p class="lead">${l.idea} Pink dashed outlines label each region and what it is for (mockup annotations, not part of the UI). Theme A, sample content only.</p>${col("light")}${col("dark")}</div></body></html>`;
};
for (const l of layouts) writeFileSync(resolve(here, `layout-${l.id}.html`), page(l));
writeFileSync(
  resolve(here, "index.html"),
  `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>micold UI layouts (#2381)</title><style>
body{margin:0;font:14px system-ui,sans-serif;background:#222;color:#eee}
header{padding:12px 20px;display:flex;gap:16px;align-items:center}
.row{display:flex;gap:12px;padding:0 12px 24px}
.row>div{flex:1;min-width:0}.row h2{font-size:14px;margin:4px 0}.row p{font-size:12px;margin:0 0 6px;color:#ccc;height:32px}
.fr{width:700px;height:calc(100vh - 130px);overflow:hidden}
iframe{width:2100px;height:calc((100vh - 130px) / 0.33);border:0;background:#888;transform:scale(0.33);transform-origin:0 0}
</style></head><body><header><b>micold UI layouts (#2381)</b><span>Three layouts, one shared theme (A). Layout is chosen first, theme second. Open layout-N.html for full size.</span></header>
<div class="row">${layouts.map((l) => `<div><h2>L${l.id}: ${l.name}</h2><p>${l.idea}</p><div class="fr"><iframe src="layout-${l.id}.html" title="${l.name}"></iframe></div></div>`).join("")}</div></body></html>`,
);
console.log("written", layouts.map((l) => l.id).join(","));
