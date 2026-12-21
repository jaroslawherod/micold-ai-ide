// Starts and stops `scripts/local-stack.sh` (process mode) for the stack spec (#1732, T038). The
// stack runs in its own process group (`detached`), so a stop reaches all three processes.
import { spawn, type ChildProcess } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { connect } from "node:net";
import { tmpdir } from "node:os";
import { delimiter, join, resolve } from "node:path";

export const STACK_API_PORT = Number(process.env.MICOLD_LOCAL_API_PORT ?? 8730);
export const STACK_WEB_PORT = Number(process.env.MICOLD_LOCAL_WEB_PORT ?? 8731);
const ROOT = resolve(__dirname, "../../../..");

export interface Stack {
  dir: string;
  stop(opts: { removeDir: boolean }): Promise<void>;
  /** What `local-stack.sh` has printed so far (stdout and stderr). */
  output(): string;
  /** The web client URL the stack printed for the person to open, with its sign-in link when it printed one (#2270). */
  printedWebUrl(): string;
  /** The daemon's log as written so far. */
  daemonLog(): string;
  /** The `client attached to daemon` lines in the daemon's log, as `{ line, build }` in order. */
  attaches(): { line: string; build: string }[];
  /** Stops the daemon alone (needs `daemonOptional`) and waits until it is gone. */
  stopDaemon(): Promise<void>;
  /** Starts a daemon again on the stack's directory (after `stopDaemon`); it is stopped with the stack. */
  startDaemon(): void;
}

function need(name: string): string {
  const v = process.env[name];
  if (!v) throw new Error(`${name} is not set: run \`mise run client-e2e-stack\``);
  // CI and mise may pass a path relative to the repository; Playwright runs in apps/client.
  return resolve(ROOT, v);
}

/** Whether something accepts a TCP connection on 127.0.0.1:<port>. */
function listening(port: number): Promise<boolean> {
  return new Promise((done) => {
    const sock = connect(port, "127.0.0.1");
    sock.once("connect", () => (sock.destroy(), done(true)));
    sock.once("error", () => done(false));
  });
}

/** Waits for both the web server and the orchestrator's API port. */
async function stackUp(child: ChildProcess, log: () => string): Promise<void> {
  const deadline = Date.now() + 60_000;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) throw new Error(`local-stack.sh exited ${child.exitCode}:\n${log()}`);
    if (log().includes("local-stack: web client")) {
      try {
        if ((await fetch(`http://127.0.0.1:${STACK_WEB_PORT}/`)).ok && (await listening(STACK_API_PORT))) return;
      } catch {
        // not listening yet
      }
    }
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`the stack did not come up in 60 s:\n${log()}`);
}

export const STACK_ENROLL_PORT = Number(process.env.MICOLD_LOCAL_ENROLL_PORT ?? 8732);
export const STACK_LINK_PORT = STACK_ENROLL_PORT + 1;

/** The fake identity provider's port and the orchestrator's test hook port (`idp: true`, #1733 M3). */
export const STACK_IDP_PORT = Number(process.env.MICOLD_LOCAL_IDP_PORT ?? 8734);
export const STACK_CONTROL_PORT = Number(process.env.MICOLD_LOCAL_CONTROL_PORT ?? 8735);

export interface StackOptions {
  /**
   * Configures GitHub and Google sign-in against `micold-fake-idp` on `STACK_IDP_PORT`, and the
   * orchestrator's `auth-test-control` hook (invites) on `STACK_CONTROL_PORT` (#1733 M3, T034).
   */
  idp?: boolean;
  /** Turns on the enrollment endpoint on `STACK_ENROLL_PORT` and the TLS link listener on `STACK_LINK_PORT` (#1729). */
  enroll?: boolean;

  /** A directory put first on the daemon's `PATH`, e.g. one holding a stand-in agent CLI. */
  pathFirst?: string;
  /** Keeps the orchestrator and web server up when the daemon alone is stopped (its pid is in `<dir>/daemon.pid`). */
  daemonOptional?: boolean;
  /**
   * The start gate's MiB per worker (`MICOLD_LOCAL_START_GATE_PER_UNIT_MIB`, #2778 T056): a value
   * above the host's memory gives a cap of one worker.
   */
  perUnitMib?: number;
}

/** Starts the stack on `dir` (a fresh directory when unset) and waits for the web server and the API. */
export async function startStack(dir = mkdtempSync(join(tmpdir(), "micold-e2e-stack-")), options: StackOptions = {}): Promise<Stack> {
  let out = "";
  const child = spawn(join(ROOT, "scripts/local-stack.sh"), [], {
    detached: true,
    stdio: ["ignore", "pipe", "pipe"],
    env: {
      ...process.env,
      ...(options.pathFirst ? { PATH: `${options.pathFirst}${delimiter}${process.env.PATH ?? ""}` } : {}),
      MICOLD_LOCAL_MODE: "process",
      MICOLD_LOCAL_DEMO: "1",
      ...(options.enroll ? { MICOLD_LOCAL_ENROLL_PORT: String(STACK_ENROLL_PORT), MICOLD_LOCAL_LINK_PORT: String(STACK_LINK_PORT) } : {}),
      ...(options.idp
        ? {
            MICOLD_LOCAL_IDP_PORT: String(STACK_IDP_PORT),
            MICOLD_LOCAL_CONTROL_PORT: String(STACK_CONTROL_PORT),
            MICOLD_LOCAL_FAKE_IDP_BIN: need("MICOLD_LOCAL_FAKE_IDP_BIN"),
          }
        : {}),
      ...(options.daemonOptional ? { MICOLD_LOCAL_DAEMON_OPTIONAL: "1" } : {}),
      ...(options.perUnitMib ? { MICOLD_LOCAL_START_GATE_PER_UNIT_MIB: String(options.perUnitMib) } : {}),
      MICOLD_LOCAL_DIR: dir,
      MICOLD_LOCAL_API_PORT: String(STACK_API_PORT),
      MICOLD_LOCAL_WEB_PORT: String(STACK_WEB_PORT),
      MICOLD_LOCAL_DAEMON_BIN: need("MICOLD_LOCAL_DAEMON_BIN"),
      MICOLD_LOCAL_WEB_DIR: need("MICOLD_LOCAL_WEB_DIR"),
    },
  });
  // The fixtures mint a local access link against this store (#1733 T047).
  process.env.MICOLD_STACK_DATA_DIR = join(dir, "orchestrator");
  child.stdout?.on("data", (d) => (out += d));
  child.stderr?.on("data", (d) => (out += d));
  const exited = new Promise<void>((r) => child.once("exit", () => r()));
  await stackUp(child, () => out);
  let restarted: ChildProcess | undefined;
  const daemonPid = () => Number(readFileSync(join(dir, "daemon.pid"), "utf8").trim());
  const daemonLog = () => {
    try {
      return readFileSync(join(dir, "daemon", "micold-daemon.log"), "utf8");
    } catch {
      return "";
    }
  };
  return {
    dir,
    output: () => out,
    printedWebUrl() {
      const url = /local-stack: web client\s+(http:\/\/\S+)/.exec(out)?.[1];
      if (!url) throw new Error(`the stack printed no web client URL:\n${out}`);
      return url;
    },
    daemonLog,
    attaches: () =>
      daemonLog()
        .split("\n")
        .filter((line) => line.includes("client attached to daemon"))
        .map((line) => ({ line, build: /client_build=(\S+)/.exec(line)?.[1] ?? "" })),
    async stopDaemon() {
      const pid = restarted?.pid ?? daemonPid();
      process.kill(pid, "SIGTERM");
      const deadline = Date.now() + 15_000;
      while (Date.now() < deadline) {
        try {
          process.kill(pid, 0);
        } catch {
          return;
        }
        await new Promise((r) => setTimeout(r, 100));
      }
      throw new Error(`the daemon (pid ${pid}) did not stop in 15 s`);
    },
    startDaemon() {
      restarted = spawn(need("MICOLD_LOCAL_DAEMON_BIN"), ["--config", join(dir, "daemon.toml")], {
        detached: true,
        stdio: "ignore",
        env: { ...process.env, XDG_RUNTIME_DIR: join(dir, "run"), ...(options.pathFirst ? { PATH: `${options.pathFirst}${delimiter}${process.env.PATH ?? ""}` } : {}) },
      });
    },
    async stop({ removeDir }) {
      if (restarted?.pid && restarted.exitCode === null) {
        try {
          process.kill(restarted.pid, "SIGTERM");
        } catch {
          // already gone
        }
      }
      if (child.exitCode === null && child.pid) {
        try {
          process.kill(-child.pid, "SIGTERM");
        } catch {
          // already gone
        }
        await exited;
      }
      if (removeDir) rmSync(dir, { recursive: true, force: true });
    },
  };
}
