// M1 mockups (#2381): writes direction-a.html, direction-b.html, direction-c.html and index.html.
// Static, self-contained (no network, no script in the output but the index's direction switch).
// Usage: node specs/2381-ui-design-rules/mockups/build.mjs, then render.mjs for the PNGs.
// The content is invented sample data; nothing here is product code or a token proposal yet.
import { writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));

// Palette, radii, density and type per direction. `u` is the spacing unit (px); every gap and padding is a multiple.
const directions = [
  {
    id: "a",
    name: "Quiet focus",
    blurb: "Conversation first. Warm neutrals, one muted accent, soft radii, relaxed spacing, the transcript and composer carry the screen.",
    font: `"Inter", system-ui, -apple-system, "Segoe UI", Roboto, sans-serif`,
    mono: `ui-monospace, "SF Mono", Menlo, Consolas, monospace`,
    light: { bg: "#faf9f6", surface: "#ffffff", surface2: "#f2f0ea", border: "#e7e4dc", text: "#2b2925", muted: "#79746b", accent: "#4a6b60", accentInk: "#ffffff", accentSoft: "#e3ece8", ok: "#4a8a58", warn: "#a8741a", err: "#b0433a", errSoft: "#f8e7e4", addBg: "#e6f2e8", delBg: "#f8e6e3", scrim: "rgba(30,28,24,.38)" },
    dark: { bg: "#1d1c1a", surface: "#252421", surface2: "#2d2c28", border: "#3a3833", text: "#ece9e2", muted: "#9b968b", accent: "#8fb8a8", accentInk: "#14211c", accentSoft: "#2a3a34", ok: "#7ab887", warn: "#d4a24e", err: "#e0796f", errSoft: "#3b2724", addBg: "#243528", delBg: "#3a2622", scrim: "rgba(0,0,0,.55)" },
    u: 5, fs: 14, fsS: 12.5, rS: 6, rM: 10, rL: 16, rPill: 999, shadow: "0 8px 28px rgba(0,0,0,.14)", sidebar: 224, rowH: 34, weightTitle: 600,
  },
  {
    id: "b",
    name: "Calm compact",
    blurb: "Neutral cool greys, one blue accent, small radii, compact spacing. Information dense but quiet; closest to an editor.",
    font: `system-ui, -apple-system, "Segoe UI", Roboto, sans-serif`,
    mono: `ui-monospace, "SF Mono", Menlo, Consolas, monospace`,
    light: { bg: "#f4f5f7", surface: "#ffffff", surface2: "#eceef2", border: "#dcdfe5", text: "#1d2129", muted: "#646b78", accent: "#2f6fed", accentInk: "#ffffff", accentSoft: "#e4ecfd", ok: "#2f8a4e", warn: "#a56a00", err: "#c0392b", errSoft: "#fbe9e6", addBg: "#e3f3e8", delBg: "#fbe6e3", scrim: "rgba(10,14,22,.4)" },
    dark: { bg: "#14161a", surface: "#1b1e23", surface2: "#23272e", border: "#2f343c", text: "#e6e8ec", muted: "#8b929e", accent: "#6c9cff", accentInk: "#0b1530", accentSoft: "#1f2a44", ok: "#5cc27d", warn: "#d9a441", err: "#f0766a", errSoft: "#3a2220", addBg: "#1d3226", delBg: "#3a2020", scrim: "rgba(0,0,0,.6)" },
    u: 4, fs: 13, fsS: 11.5, rS: 4, rM: 6, rL: 8, rPill: 999, shadow: "0 6px 20px rgba(0,0,0,.16)", sidebar: 208, rowH: 28, weightTitle: 600,
  },
  {
    id: "c",
    name: "Flat and dense",
    blurb: "Near monochrome, hairline borders instead of fills, the smallest radii, the densest spacing, monospace for paths, ids and code. Accent is ink.",
    font: `"Inter", system-ui, -apple-system, "Segoe UI", Roboto, sans-serif`,
    mono: `"JetBrains Mono", ui-monospace, "SF Mono", Menlo, Consolas, monospace`,
    light: { bg: "#ffffff", surface: "#ffffff", surface2: "#f5f5f5", border: "#dadada", text: "#111111", muted: "#6a6a6a", accent: "#111111", accentInk: "#ffffff", accentSoft: "#efefef", ok: "#1f7a3d", warn: "#8a5a00", err: "#b3261e", errSoft: "#fdecea", addBg: "#e8f5ec", delBg: "#fdebe9", scrim: "rgba(0,0,0,.35)" },
    dark: { bg: "#0e0e0e", surface: "#0e0e0e", surface2: "#171717", border: "#2c2c2c", text: "#ededed", muted: "#8c8c8c", accent: "#ededed", accentInk: "#0e0e0e", accentSoft: "#222222", ok: "#5fc183", warn: "#d1a03f", err: "#f2776e", errSoft: "#2e1a18", addBg: "#14291b", delBg: "#2e1816", scrim: "rgba(0,0,0,.6)" },
    u: 3.5, fs: 12.5, fsS: 11, rS: 2, rM: 3, rL: 4, rPill: 4, shadow: "none", sidebar: 192, rowH: 24, weightTitle: 600,
  },
];

const css = (d) => {
  const vars = (p) => Object.entries(p).map(([k, v]) => `--${k.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase())}:${v}`).join(";");
  return `
*{box-sizing:border-box;margin:0}
body{font-family:${d.font};background:#888;color:#222;padding:24px}
.sheet{display:grid;grid-template-columns:repeat(2,780px);gap:32px;justify-content:center}
.sheet>h1{grid-column:1/3;font:600 22px ${d.font};color:#fff}
.sheet>p.lead{grid-column:1/3;font:14px/1.5 ${d.font};color:#eee;max-width:900px;margin-top:-20px}
.col>h2{font:600 15px ${d.font};color:#fff;margin:0 0 12px}
.cap{font:12px ${d.font};color:#f2f2f2;margin:18px 0 6px}
.board{width:780px;height:470px;overflow:hidden;position:relative;border-radius:6px}
.board[data-theme=light]{${vars(d.light)}}
.board[data-theme=dark]{${vars(d.dark)}}
.app{--u:${d.u}px;--fs:${d.fs}px;--fs-s:${d.fsS}px;--r-s:${d.rS}px;--r-m:${d.rM}px;--r-l:${d.rL}px;--r-pill:${d.rPill}px;--shadow:${d.shadow};--row:${d.rowH}px;
  width:100%;height:100%;display:flex;background:var(--bg);color:var(--text);font:var(--fs)/1.45 ${d.font};position:relative}
.mono{font-family:${d.mono}}
.muted{color:var(--muted)}.sm{font-size:var(--fs-s)}
.side{width:${d.sidebar}px;flex:none;background:var(--surface2);border-right:1px solid var(--border);padding:calc(var(--u)*2);display:flex;flex-direction:column;gap:calc(var(--u)*.5)}
.side .brand{font-weight:${d.weightTitle};padding:var(--u) var(--u) calc(var(--u)*2)}
.side .grp{font-size:var(--fs-s);color:var(--muted);padding:calc(var(--u)*2) var(--u) var(--u);letter-spacing:.02em}
.item{height:var(--row);display:flex;align-items:center;gap:calc(var(--u)*1.5);padding:0 calc(var(--u)*1.5);border-radius:var(--r-s);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.item.sel{background:var(--accent-soft)}
.item .dot{width:7px;height:7px;border-radius:50%;background:var(--muted);flex:none}
.dot.ok{background:var(--ok)!important}.dot.warn{background:var(--warn)!important}.dot.err{background:var(--err)!important}
.main{flex:1;min-width:0;display:flex;flex-direction:column}
.top{height:calc(var(--u)*10);border-bottom:1px solid var(--border);display:flex;align-items:center;gap:calc(var(--u)*2);padding:0 calc(var(--u)*3);flex:none}
.top .title{font-weight:${d.weightTitle}}
.spacer{flex:1}
.body{flex:1;min-height:0;overflow:hidden;padding:calc(var(--u)*4);display:flex;flex-direction:column;gap:calc(var(--u)*3)}
.btn{display:inline-flex;align-items:center;justify-content:center;gap:var(--u);height:calc(var(--u)*7.5);padding:0 calc(var(--u)*3);border-radius:var(--r-m);border:1px solid transparent;font:inherit;font-weight:500;white-space:nowrap}
.btn.primary{background:var(--accent);color:var(--accent-ink)}
.btn.tonal{background:var(--accent-soft);color:var(--text)}
.btn.outline{border-color:var(--border);color:var(--text);background:transparent}
.btn.text{color:var(--accent);padding:0 calc(var(--u)*2)}
.btn.danger{background:var(--err);color:#fff}
.btn.sm{height:calc(var(--u)*6)}
.card{background:var(--surface);border:1px solid var(--border);border-radius:var(--r-l);padding:calc(var(--u)*3)}
.card h3{font-size:var(--fs);font-weight:${d.weightTitle}}
.cards{display:grid;grid-template-columns:repeat(2,1fr);gap:calc(var(--u)*3)}
.pill{display:inline-flex;align-items:center;gap:calc(var(--u)*1);height:calc(var(--u)*4.5);padding:0 calc(var(--u)*1.75);border-radius:var(--r-pill);background:var(--surface2);font-size:var(--fs-s);color:var(--muted);border:1px solid var(--border)}
.pill.ok{color:var(--ok)}.pill.err{color:var(--err);background:var(--err-soft)}.pill.warn{color:var(--warn)}
.msg{display:flex;flex-direction:column;gap:var(--u);max-width:560px}
.msg.user{align-self:flex-end;background:var(--surface2);border-radius:var(--r-l);padding:calc(var(--u)*2) calc(var(--u)*3)}
.tool{border:1px solid var(--border);border-radius:var(--r-m);background:var(--surface);overflow:hidden}
.tool .hd{display:flex;align-items:center;gap:calc(var(--u)*2);padding:calc(var(--u)*1.5) calc(var(--u)*2.5);background:var(--surface2);font-size:var(--fs-s)}
.tool .bd{padding:calc(var(--u)*2) calc(var(--u)*2.5);font:var(--fs-s)/1.5 ${d.mono}}
.tool.fail{border-color:var(--err)}
.composer{margin:0 calc(var(--u)*4) calc(var(--u)*4);border:1px solid var(--border);border-radius:var(--r-l);background:var(--surface);padding:calc(var(--u)*2.5) calc(var(--u)*3);display:flex;flex-direction:column;gap:calc(var(--u)*2);box-shadow:var(--shadow)}
.composer .ph{color:var(--muted);min-height:calc(var(--u)*7)}
.composer .row{display:flex;align-items:center;gap:calc(var(--u)*2)}
.icon{width:calc(var(--u)*6.5);height:calc(var(--u)*6.5);border-radius:var(--r-m);display:inline-flex;align-items:center;justify-content:center;border:1px solid var(--border);color:var(--muted)}
.send{background:var(--accent);color:var(--accent-ink);border-color:transparent}
.menu{position:absolute;background:var(--surface);border:1px solid var(--border);border-radius:var(--r-l);box-shadow:var(--shadow);padding:var(--u);min-width:200px}
.field{display:flex;flex-direction:column;gap:var(--u)}
.input{height:calc(var(--u)*8.5);border:1px solid var(--border);border-radius:var(--r-m);padding:0 calc(var(--u)*2.5);display:flex;align-items:center;background:var(--surface)}
.seg{display:inline-flex;border:1px solid var(--border);border-radius:var(--r-m);overflow:hidden}
.seg span{padding:0 calc(var(--u)*3);height:calc(var(--u)*7);display:flex;align-items:center}
.seg span.on{background:var(--accent-soft);font-weight:500}
.toggle{width:34px;height:18px;border-radius:99px;background:var(--accent);position:relative}
.toggle:after{content:"";position:absolute;right:2px;top:2px;width:14px;height:14px;border-radius:50%;background:var(--accent-ink)}
.scrim{position:absolute;inset:0;background:var(--scrim);display:flex;align-items:center;justify-content:center}
.dialog{width:380px;background:var(--surface);border:1px solid var(--border);border-radius:var(--r-l);box-shadow:var(--shadow);padding:calc(var(--u)*5);display:flex;flex-direction:column;gap:calc(var(--u)*3.5)}
.dialog h3{font-size:calc(var(--fs)*1.2);font-weight:${d.weightTitle}}
.actions{display:flex;justify-content:flex-end;gap:calc(var(--u)*2)}
.banner{display:flex;align-items:center;gap:calc(var(--u)*2.5);padding:calc(var(--u)*2) calc(var(--u)*4);background:var(--err-soft);color:var(--err);border-bottom:1px solid var(--border)}
.center{flex:1;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:calc(var(--u)*3);text-align:center;padding:calc(var(--u)*6)}
.glyph{width:calc(var(--u)*14);height:calc(var(--u)*14);border-radius:var(--r-l);background:var(--surface2);border:1px solid var(--border);display:flex;align-items:center;justify-content:center;color:var(--muted);font-size:calc(var(--fs)*1.6)}
.files{width:220px;flex:none;border-right:1px solid var(--border);padding:calc(var(--u)*2);display:flex;flex-direction:column;gap:calc(var(--u)*.5)}
.diff{flex:1;font:var(--fs-s)/1.6 ${d.mono};overflow:hidden}
.diff div{padding:0 calc(var(--u)*3);white-space:pre}
.diff .add{background:var(--add-bg)}.diff .del{background:var(--del-bg)}.diff .hunk{color:var(--muted);background:var(--surface2)}
.side .item{height:calc(var(--row) - 4px)}
.side .btn.new{height:calc(var(--u)*5.5);padding:0 calc(var(--u)*2);font-size:var(--fs-s);align-self:flex-start;margin:0 var(--u)}
.lv{display:flex;align-items:center;gap:var(--u);height:calc(var(--row) - 4px);padding-right:calc(var(--u)*1.5);border-radius:var(--r-s);white-space:nowrap;overflow:hidden}
.lv .k{flex:none;width:calc(var(--u)*3.6);height:calc(var(--u)*3.6);border-radius:var(--r-s);display:inline-flex;align-items:center;justify-content:center;font:700 9px ${d.font};color:var(--accent-ink);background:var(--muted)}
.lv.d{font-size:var(--fs-s);font-weight:700;letter-spacing:.04em;text-transform:uppercase;color:var(--muted);margin-top:var(--u)}
.lv.d .k{background:var(--text);color:var(--bg)}
.lv.p{font-weight:600;padding-left:calc(var(--u)*2.5)}
.lv.p .k{background:var(--accent);color:var(--accent-ink)}
.lv.w{padding-left:calc(var(--u)*6);font-family:${d.mono};font-size:var(--fs-s)}
.lv.w .k{background:transparent;color:var(--muted);border:1px solid var(--muted)}
.lv.w.sel{background:var(--accent-soft)}
.lv .dot{width:7px;height:7px;border-radius:50%;background:var(--muted);flex:none;margin-left:auto}
.lv .tag{margin-left:auto;font:500 10px ${d.font};text-transform:none;letter-spacing:0;color:var(--ok)}
.tree{border-left:1px solid var(--border);margin-left:calc(var(--u)*2.5)}
.chip{display:inline-flex;align-items:center;gap:var(--u);height:calc(var(--u)*6);padding:0 calc(var(--u)*2.25);border:1px solid var(--border);border-radius:var(--r-m);background:var(--surface);color:var(--text);font-size:var(--fs-s);white-space:nowrap}
.chip .c{color:var(--muted)}
.chip.ico{padding:0;width:calc(var(--u)*6);justify-content:center;color:var(--muted)}
.chip.send{background:var(--accent);color:var(--accent-ink);border-color:transparent}
.sgrid{display:grid;grid-template-columns:repeat(2,1fr);gap:calc(var(--u)*3);align-content:start}
.sgrid .card{padding:calc(var(--u)*3)}
.sgrid .card h3{margin-bottom:var(--u);font-size:var(--fs-s);text-transform:uppercase;letter-spacing:.04em;color:var(--muted)}
.sgrid .card .srow:last-child{border-bottom:0}
.settings{display:flex;flex:1;min-height:0}
.snav{width:180px;flex:none;border-right:1px solid var(--border);padding:calc(var(--u)*3) calc(var(--u)*2);display:flex;flex-direction:column;gap:calc(var(--u)*.5)}
.srow{display:flex;align-items:center;justify-content:space-between;gap:calc(var(--u)*4);padding:calc(var(--u)*2.5) 0;border-bottom:1px solid var(--border)}
`;
};

const dot = (c = "") => `<span class="dot ${c}"></span>`;
const lv = (c, k, label, extra = "", sel = false) => `<div class="lv ${c}${sel ? " sel" : ""}"><span class="k">${k}</span>${label}${extra}</div>`;
const side = (sel = 1) => `
<div class="side">
  <div style="display:flex;align-items:center;justify-content:space-between"><div class="brand" style="padding-bottom:var(--u)">micold</div><span class="btn primary new">+ New</span></div>
  <div class="grp" style="padding-top:var(--u)">TREE</div>
  ${lv("d", "D", "workstation", `<span class="tag">online</span>`)}
  ${lv("p", "P", "atlas-api")}
  <div class="tree" style="margin-left:calc(var(--u)*6)">
  ${lv("w", "W", "main", dot("ok"), sel === 0)}
  ${lv("w", "W", "feature-login", dot("warn"), sel === 1)}
  ${lv("w", "W", "fix-paging", dot())}</div>
  ${lv("p", "P", "docs-site")}
  <div class="grp">SESSIONS</div>
  <div class="item">${dot("ok")} Add retry to client</div>
  <div class="item ${sel === 2 ? "sel" : ""}">${dot("warn")} Login form review</div>
  <div class="item">${dot()} Paging bug</div>
  <div class="spacer"></div>
  <div class="item muted sm">Settings</div>
</div>`;
const top = (title, extra = "") => `<div class="top"><span class="title">${title}</span><span class="pill">feature-login</span><span class="spacer"></span>${extra}<span class="icon">⋯</span></div>`;
const composer = (menu = false) => `
<div class="composer" style="position:relative">
  <div class="ph">Ask the agent to work on feature-login</div>
  <div class="row"><span class="chip"><span class="c">Model</span> Sonnet ▾</span><span class="chip"><span class="c">Mode</span> Plan ▾</span><span class="chip"><span class="c">Effort</span> Medium ▾</span><span class="chip">Attach</span><span class="spacer"></span><span class="muted sm">Enter to send</span><span class="chip ico send">↑</span></div>
  ${menu ? `<div class="menu" style="left:calc(var(--u)*3);bottom:calc(var(--u)*17)">${["Sonnet", "Opus", "Haiku"].map((t, i) => `<div class="item ${i === 0 ? "sel" : ""}">${t}</div>`).join("")}</div>` : ""}
</div>`;

const boards = {
  shell: ["Shell: sidebar tree (D daemon, P project, worktree) and session list", () => `${side(2)}<div class="main">${top("Overview", `<span class="btn primary sm">New session</span>`)}
    <div class="body"><div class="cards">
      ${[["Login form review", "feature-login", "warn", "Waiting for you", "2 min"], ["Add retry to client", "main", "ok", "Running", "now"], ["Paging bug", "fix-paging", "", "Idle", "1 h"], ["Docs search index", "docs-site", "ok", "Running", "now"]]
        .map(([t, w, s, st, ago]) => `<div class="card"><div style="display:flex;justify-content:space-between;gap:8px"><h3>${t}</h3><span class="pill ${s}">${st}</span></div><div class="muted sm mono" style="margin-top:calc(var(--u)*1)">${w}</div><div class="muted sm" style="margin-top:calc(var(--u)*3)">Updated ${ago} ago</div></div>`).join("")}
    </div></div></div>`],
  transcript: ["Transcript with tool cards", () => `${side(2)}<div class="main">${top("Login form review")}
    <div class="body" style="gap:calc(var(--u)*3.5)">
      <div class="msg user">Add validation to the login form and show the error under the field.</div>
      <div class="msg">I'll read the form first, then add the check.
        <div class="tool"><div class="hd"><span class="dot ok" style="width:7px;height:7px;border-radius:50%"></span><b>Read</b><span class="mono muted">src/login/Form.tsx</span><span class="spacer"></span><span class="muted">48 lines</span></div></div>
        <div class="tool"><div class="hd"><span class="dot ok" style="width:7px;height:7px;border-radius:50%"></span><b>Edit</b><span class="mono muted">src/login/Form.tsx</span><span class="spacer"></span><span class="pill ok">+6 -1</span></div>
          <div class="bd"><div style="background:var(--del-bg)">- if (!email) return;</div><div style="background:var(--add-bg)">+ if (!isEmail(email)) {</div><div style="background:var(--add-bg)">+   setError(t("login.emailInvalid"));</div><div style="background:var(--add-bg)">+   return;</div><div style="background:var(--add-bg)">+ }</div></div></div>
        <div class="tool fail"><div class="hd"><span class="dot err" style="width:7px;height:7px;border-radius:50%"></span><b>Bash</b><span class="mono muted">pnpm test login</span><span class="spacer"></span><span class="pill err">exit 1</span></div></div>
      </div>
    </div>${composer()}</div>`],
  composer: ["Composer: one control row, every control a same-style chip; Model menu open", () => `${side(2)}<div class="main">${top("Login form review")}<div class="body"><div class="msg">Tests failed on the empty password case. Want me to fix it?</div></div>${composer(true)}</div>`],
  changes: ["Changes and diff view", () => `${side(1)}<div class="main">${top("Changes", `<span class="muted sm mono">against main · 2 ahead</span>`)}
    <div style="display:flex;flex:1;min-height:0"><div class="files">
      ${[["M", "src/login/Form.tsx", 1], ["M", "src/login/api.ts", 0], ["A", "src/login/validate.ts", 0], ["?", "docs/login.md", 0]].map(([k, f, s]) => `<div class="item ${s ? "sel" : ""} mono sm"><span class="muted">${k}</span>${f.split("/").pop()}</div>`).join("")}</div>
      <div class="diff"><div class="hunk">@@ -12,7 +12,10 @@ export function LoginForm()</div><div> const [email, setEmail] = useState("");</div><div class="del">-  if (!email) return;</div><div class="add">+  if (!isEmail(email)) {</div><div class="add">+    setError(t("login.emailInvalid"));</div><div class="add">+    return;</div><div class="add">+  }</div><div> await signIn(email, password);</div><div> </div><div class="hunk">@@ -40,4 +43,6 @@</div><div> return (</div><div class="add">+  <ErrorText id="email-error" text={error} /></div><div>   <Field value={email} /></div></div></div></div>`],
  settings: ["Settings: full width, sections in a grid (no sidebar, wide screen used)", () => `<div class="main">${top("Settings")}
    <div class="settings"><div class="snav" style="width:140px">${["Account", "Appearance", "Projects", "Daemons", "Integrations", "Tokens"].map((t, i) => `<div class="item ${i === 1 ? "sel" : ""}">${t}</div>`).join("")}</div>
      <div class="body sgrid" style="padding-top:calc(var(--u)*3)">
        <div class="card"><h3>Appearance</h3>
          <div class="srow"><div>Theme</div><div class="seg"><span>System</span><span class="on">Light</span><span>Dark</span></div></div>
          <div class="srow"><div>Language</div><div class="input" style="width:120px">English</div></div></div>
        <div class="card"><h3>Transcript</h3>
          <div class="srow"><div>Compact tool output</div><div class="toggle"></div></div>
          <div class="srow"><div>Show raw events</div><div class="toggle" style="background:var(--border)"></div></div></div>
        <div class="card"><h3>Daemons</h3>
          <div class="srow"><div>workstation<div class="muted sm mono">127.0.0.1:7421</div></div><span class="pill ok">online</span></div>
          <div class="srow"><div>build-box<div class="muted sm mono">10.0.0.8:7421</div></div><span class="pill">offline</span></div></div>
        <div class="card"><h3>Tokens</h3>
          <div class="srow"><div>CI token<div class="muted sm">Created 3 d ago</div></div><span class="btn outline sm">Revoke</span></div>
          <div class="srow"><div>Laptop<div class="muted sm">Created 2 w ago</div></div><span class="btn outline sm">Revoke</span></div></div>
      </div></div></div>`],
  dialog: ["Dialog", () => `${side(2)}<div class="main">${top("Overview")}<div class="body"><div class="cards"><div class="card"><h3>Login form review</h3></div><div class="card"><h3>Paging bug</h3></div></div></div></div>
    <div class="scrim"><div class="dialog"><h3>New session</h3><div class="field"><span class="sm muted">Worktree</span><div class="input">feature-login</div></div><div class="field"><span class="sm muted">Agent</span><div class="seg" style="align-self:flex-start"><span class="on">Claude</span><span>Codex</span></div></div><div class="actions"><span class="btn text">Cancel</span><span class="btn primary">Start</span></div></div></div>`],
  empty: ["Empty state", () => `${side(-1)}<div class="main">${top("Overview")}<div class="center"><div class="glyph">◌</div><h3 style="font-weight:${d_w()}">No sessions yet</h3><div class="muted" style="max-width:320px">Start a session in a worktree and it shows up here, with its status and the last change.</div><span class="btn primary">New session</span></div></div>`],
  error: ["Error state", () => `${side(2)}<div class="main"><div class="banner"><b>Connection lost.</b> Reconnecting to the daemon in 4 s.<span class="spacer"></span><span class="btn outline sm">Retry now</span></div>${top("Login form review")}
    <div class="body"><div class="msg">Running the tests.<div class="tool fail"><div class="hd"><span class="dot err" style="width:7px;height:7px;border-radius:50%"></span><b>Bash</b><span class="mono muted">pnpm test login</span><span class="spacer"></span><span class="pill err">exit 1</span></div><div class="bd">FAIL src/login/Form.test.tsx<br>  ✕ rejects an empty password (12 ms)<br>Expected: "Enter a password"<br>Received: undefined</div></div></div></div>${composer()}</div>`],
};
let dw = 600;
const d_w = () => dw;

const page = (d) => {
  dw = d.weightTitle;
  const col = (theme) => `<div class="col"><h2>${theme === "light" ? "Light" : "Dark"}</h2>${Object.entries(boards).map(([k, [cap, fn]]) => `<div class="cap">${cap}</div><div class="board" id="${k}-${theme}" data-theme="${theme}"><div class="app">${fn()}</div></div>`).join("")}</div>`;
  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Direction ${d.id.toUpperCase()}: ${d.name} (#2381 mockup)</title><style>${css(d)}</style></head><body><div class="sheet"><h1>Direction ${d.id.toUpperCase()}: ${d.name}</h1><p class="lead">${d.blurb} Sample content only.</p>${col("light")}${col("dark")}</div></body></html>`;
};

for (const d of directions) writeFileSync(resolve(here, `direction-${d.id}.html`), page(d));
writeFileSync(
  resolve(here, "index.html"),
  `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>micold UI directions (#2381)</title><style>
body{margin:0;font:14px system-ui,sans-serif;background:#222;color:#eee}
header{padding:12px 20px;display:flex;gap:16px;align-items:center;position:sticky;top:0;background:#222;z-index:1}
header label{display:flex;gap:6px;align-items:center}
.row{display:flex;gap:12px;padding:0 12px 24px}
.row div{flex:1;min-width:0}
.row h2{font-size:14px;margin:4px 0}
iframe{width:1700px;height:calc((100vh - 110px) / 0.4);border:0;background:#888;transform:scale(0.4);transform-origin:0 0}
.fr{width:680px;height:calc(100vh - 110px);overflow:hidden}
</style></head><body><header><b>micold UI directions (#2381)</b><span>Side by side. Each direction shows light and dark; miniature of each sheet; open the direction file for full size.</span></header>
<div class="row">${directions.map((d) => `<div><h2>${d.id.toUpperCase()}: ${d.name}</h2><div class="fr"><iframe src="direction-${d.id}.html" title="${d.name}"></iframe></div></div>`).join("")}</div></body></html>`,
);
console.log("written", directions.map((d) => d.id).join(","));
