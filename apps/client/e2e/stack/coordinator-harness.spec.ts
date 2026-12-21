// #2778 M2 (T019, T020, US5, FR-090 to FR-097, SC-015): the harness of a several-repository
// workspace against the real Claude Code CLI's permission and skill machinery, with no model: the
// CLI talks to a local scripted Messages API that answers each request with the next scripted tool
// call, and the tool results it sends back are what the cases assert on. The workspace root is
// laid out as the daemon does (`workspace_root.rs`): `<root>/<label>` links to each worktree, the
// harness's `.claude/` and `CLAUDE.md` are copied to the root, and the per-session `--settings`
// file carries the managed and anchored deny rules (`hooks.rs`, `with_workspace_deny`).
//
// Probe result (T019, CLI 2.1.353; the pin is `CLAUDE_CODE_VERSION` in Dockerfile.orchestrator):
//  (a) a nested `.claude/skills` is discovered on demand through the link; a nested `CLAUDE.md` is
//      NOT loaded on demand when the file is read through a link, because the CLI resolves the
//      link and the target is outside the working directory. Fallback: `--add-dir <worktree>` for
//      each repository with `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD=1` delivers it.
//  (b) a subdirectory's `.claude/settings.json` deny is not applied.
//  (c) a root skill shadows a nested one of the same name; a `--settings` deny under `./web/`
//      blocks only there.
// Project hooks load only in a workspace the CLI trusts (`hasTrustDialogAccepted`); the cases that
// need them accept it in a private `CLAUDE_CONFIG_DIR`.
import { spawn } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { createServer, type Server } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { expect, test } from "@playwright/test";

interface Step {
  name: string;
  input: Record<string, unknown>;
}

interface Run {
  /** Each scripted step's tool result text, by step index. */
  results: string[];
  /** Whether any request carried `needle`. */
  saw: (needle: string) => boolean;
}

function put(path: string, text: string): void {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
}

/** `command` the way `wrap_hook` wraps a harness hook: in the harness worktree, project dir set. */
function wrapHook(harness: string, command: string): string {
  const dir = `'${harness.replace(/'/g, `'\\''`)}'`;
  return `cd ${dir} && CLAUDE_PROJECT_DIR=${dir} ${command}`;
}

interface Workspace {
  base: string;
  root: string;
  api: string;
  web: string;
  hookLog: string;
  config: string;
  settings: string;
  stop: () => void;
}

/** Two worktrees, `api` the harness and `web` another, laid out under a workspace root. */
function workspace(opts: { webHookLogs?: boolean } = {}): Workspace {
  const base = mkdtempSync(join(tmpdir(), "micold-e2e-harness-"));
  const [api, web, root] = [
    join(base, "api"),
    join(base, "web"),
    join(base, "root"),
  ] as [string, string, string];
  const hookLog = join(base, "hook.log");
  writeFileSync(hookLog, "");
  put(join(api, "CLAUDE.md"), "API HARNESS");
  put(join(api, "secrets/key.txt"), "secretA");
  put(join(api, "src/a.txt"), "apiA");
  put(
    join(api, ".claude/skills/lint/SKILL.md"),
    "---\nname: lint\ndescription: api lint\n---\nAPI LINT SKILL\n",
  );
  put(
    join(api, ".claude/settings.json"),
    JSON.stringify({
      hooks: {
        PostToolUse: [
          {
            matcher: "Read",
            hooks: [
              {
                type: "command",
                command: wrapHook(
                  api,
                  `sh -c 'echo "pwd=$(pwd) proj=$CLAUDE_PROJECT_DIR input=$(cat)" >> ${hookLog}'`,
                ),
              },
            ],
          },
        ],
      },
    }),
  );
  put(
    join(api, ".mcp.json"),
    JSON.stringify({ mcpServers: { apimcp: { command: "true" } } }),
  );
  put(join(web, "CLAUDE.md"), "WEB NESTED CLAUDE");
  put(join(web, "secrets/key.txt"), "secretW");
  put(join(web, "src/a.txt"), "webA");
  put(
    join(web, ".claude/skills/lint/SKILL.md"),
    "---\nname: lint\ndescription: web lint\n---\nWEB LINT SKILL\n",
  );
  put(
    join(web, ".claude/skills/webonly/SKILL.md"),
    "---\nname: webonly\ndescription: web only\n---\nWEB ONLY SKILL\n",
  );
  put(
    join(web, ".claude/settings.json"),
    JSON.stringify({
      permissions: { deny: ["Read(./src/**)"] },
      hooks: opts.webHookLogs
        ? {
            PostToolUse: [
              {
                matcher: "Read",
                hooks: [
                  { type: "command", command: `echo WEBHOOK >> ${hookLog}` },
                ],
              },
            ],
          }
        : {},
    }),
  );
  // The root: links to the worktrees, the harness's files copied.
  mkdirSync(root, { recursive: true });
  symlinkSync(api, join(root, "api"));
  symlinkSync(web, join(root, "web"));
  put(join(root, "CLAUDE.md"), readFileSync(join(api, "CLAUDE.md"), "utf8"));
  put(join(root, ".mcp.json"), readFileSync(join(api, ".mcp.json"), "utf8"));
  put(
    join(root, ".claude/settings.json"),
    readFileSync(join(api, ".claude/settings.json"), "utf8"),
  );
  put(
    join(root, ".claude/skills/lint/SKILL.md"),
    readFileSync(join(api, ".claude/skills/lint/SKILL.md"), "utf8"),
  );
  // The per-session `--settings` file: the anchored deny of `web` (FR-093).
  const settings = join(base, "session-settings.json");
  writeFileSync(
    settings,
    JSON.stringify({ permissions: { deny: ["Read(./web/secrets/**)"] } }),
  );
  // A private CLAUDE_CONFIG_DIR that trusts the root, so project hooks load.
  const config = join(base, "config");
  put(
    join(config, ".claude.json"),
    JSON.stringify({
      hasCompletedOnboarding: true,
      projects: { [root]: { hasTrustDialogAccepted: true } },
    }),
  );
  return {
    base,
    root,
    api,
    web,
    hookLog,
    config,
    settings,
    stop: () => rmSync(base, { recursive: true, force: true }),
  };
}

/** Run the CLI once in `ws.root` over the scripted `steps`. */
async function run(
  ws: Workspace,
  steps: Step[],
  extra: { args?: string[]; env?: Record<string, string> } = {},
): Promise<Run> {
  const byId = new Map<string, string>();
  const bodies: string[] = [];
  let n = 0;
  const server: Server = createServer((req, res) => {
    let body = "";
    req.on("data", (d) => (body += d));
    req.on("end", () => {
      if (!req.url?.startsWith("/v1/messages")) {
        res.writeHead(404).end("{}");
        return;
      }
      bodies.push(body);
      const j = JSON.parse(body) as {
        model: string;
        messages: { content: unknown }[];
      };
      for (const m of j.messages) {
        if (!Array.isArray(m.content)) continue;
        for (const c of m.content as {
          type: string;
          tool_use_id?: string;
          content?: unknown;
        }[]) {
          if (c.type === "tool_result" && c.tool_use_id) {
            byId.set(
              c.tool_use_id,
              typeof c.content === "string"
                ? c.content
                : JSON.stringify(c.content),
            );
          }
        }
      }
      res.writeHead(200, { "content-type": "text/event-stream" });
      const ev = (type: string, data: object) =>
        res.write(
          `event: ${type}\ndata: ${JSON.stringify({ type, ...data })}\n\n`,
        );
      ev("message_start", {
        message: {
          id: `m${n}`,
          type: "message",
          role: "assistant",
          model: j.model,
          content: [],
          stop_reason: null,
          usage: { input_tokens: 1, output_tokens: 1 },
        },
      });
      const step = steps[n];
      n += 1;
      if (step) {
        ev("content_block_start", {
          index: 0,
          content_block: {
            type: "tool_use",
            id: `toolu_${n}`,
            name: step.name,
            input: {},
          },
        });
        ev("content_block_delta", {
          index: 0,
          delta: {
            type: "input_json_delta",
            partial_json: JSON.stringify(step.input),
          },
        });
        ev("content_block_stop", { index: 0 });
        ev("message_delta", {
          delta: { stop_reason: "tool_use" },
          usage: { output_tokens: 1 },
        });
      } else {
        ev("content_block_start", {
          index: 0,
          content_block: { type: "text", text: "" },
        });
        ev("content_block_delta", {
          index: 0,
          delta: { type: "text_delta", text: "done" },
        });
        ev("content_block_stop", { index: 0 });
        ev("message_delta", {
          delta: { stop_reason: "end_turn" },
          usage: { output_tokens: 1 },
        });
      }
      ev("message_stop", {});
      res.end();
    });
  });
  await new Promise<void>((ok) => server.listen(0, "127.0.0.1", ok));
  const port = (server.address() as { port: number }).port;
  try {
    await new Promise<void>((done, fail) => {
      const child = spawn(
        "claude",
        [
          "-p",
          "go",
          "--settings",
          ws.settings,
          "--allowedTools",
          "Read",
          "Skill",
          "--permission-mode",
          "default",
          ...(extra.args ?? []),
        ],
        {
          cwd: ws.root,
          stdio: "ignore",
          // A clean environment: nothing of the host's CLAUDE_* settings reaches the CLI.
          env: {
            PATH: process.env.PATH ?? "",
            HOME: process.env.HOME ?? "",
            NODE_EXTRA_CA_CERTS: process.env.NODE_EXTRA_CA_CERTS ?? "",
            CLAUDE_CONFIG_DIR: ws.config,
            ANTHROPIC_BASE_URL: `http://127.0.0.1:${port}`,
            ANTHROPIC_API_KEY: "sk-test",
            ...(extra.env ?? {}),
          } as unknown as NodeJS.ProcessEnv,
        },
      );
      child.on("error", fail);
      child.on("close", () => done());
    });
  } finally {
    server.close();
  }
  return {
    results: steps.map((_, i) => byId.get(`toolu_${i + 1}`) ?? ""),
    saw: (needle) => bodies.some((b) => b.includes(needle)),
  };
}

const read = (path: string): Step => ({
  name: "Read",
  input: { file_path: path },
});
const DENIED = /denied by your permission settings/;

test.describe("harness of a several-repository workspace (SC-015)", () => {
  test.describe.configure({ mode: "serial" });

  test("(c) a deny anchored under ./web blocks in web and not in api", async () => {
    const ws = workspace();
    try {
      const out = await run(ws, [
        read(join(ws.root, "web/secrets/key.txt")),
        read(join(ws.root, "api/secrets/key.txt")),
      ]);
      expect(out.results[0]).toMatch(DENIED);
      expect(out.results[1]).toContain("secretA");
    } finally {
      ws.stop();
    }
  });

  test("(b) a subdirectory's settings.json is not read", async () => {
    const ws = workspace();
    try {
      const out = await run(ws, [read(join(ws.root, "web/src/a.txt"))]);
      expect(out.results[0]).toContain("webA");
      expect(out.results[0]).not.toMatch(DENIED);
    } finally {
      ws.stop();
    }
  });

  test("(c) a root skill shadows a nested one and a nested-only skill is found on demand", async () => {
    const ws = workspace();
    try {
      const out = await run(ws, [
        read(join(ws.root, "web/src/a.txt")),
        { name: "Skill", input: { skill: "lint" } },
      ]);
      expect(out.saw("API LINT SKILL")).toBe(true);
      expect(out.saw("WEB LINT SKILL")).toBe(false);
      expect(out.saw("webonly")).toBe(true);
    } finally {
      ws.stop();
    }
  });

  test("(a) a nested CLAUDE.md reaches the session through --add-dir, not through the link alone", async () => {
    const ws = workspace();
    try {
      const alone = await run(ws, [read(join(ws.root, "web/src/a.txt"))]);
      expect(alone.saw("API HARNESS")).toBe(true);
      expect(alone.saw("WEB NESTED CLAUDE")).toBe(false);
      const fallback = await run(ws, [read(join(ws.root, "web/src/a.txt"))], {
        args: ["--add-dir", ws.web],
        env: { CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD: "1" },
      });
      expect(fallback.saw("WEB NESTED CLAUDE")).toBe(true);
      // The deny still holds with the directory added.
      const denied = await run(
        ws,
        [read(join(ws.root, "web/secrets/key.txt"))],
        {
          args: ["--add-dir", ws.web],
          env: { CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD: "1" },
        },
      );
      expect(denied.results[0]).toMatch(DENIED);
    } finally {
      ws.stop();
    }
  });

  test("the api hook runs in the harness worktree with CLAUDE_PROJECT_DIR set and the root as cwd of its input; web's hook does not run", async () => {
    const ws = workspace({ webHookLogs: true });
    try {
      await run(ws, [read(join(ws.root, "api/src/a.txt"))]);
      expect(existsSync(ws.hookLog)).toBe(true);
      const log = readFileSync(ws.hookLog, "utf8");
      expect(log).toContain(`pwd=${ws.api} proj=${ws.api}`);
      expect(log).toContain(`"cwd":"${ws.root}"`);
      expect(log).not.toContain("WEBHOOK");
    } finally {
      ws.stop();
    }
  });

  test("a managed deny is not loosened by a harness allow", async () => {
    const ws = workspace();
    try {
      put(
        join(ws.root, ".claude/settings.json"),
        JSON.stringify({ permissions: { allow: ["Read(./web/secrets/**)"] } }),
      );
      const out = await run(ws, [read(join(ws.root, "web/secrets/key.txt"))]);
      expect(out.results[0]).toMatch(DENIED);
    } finally {
      ws.stop();
    }
  });
});
