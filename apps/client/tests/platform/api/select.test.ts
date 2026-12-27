import fs from "fs";
import path from "path";
import { selectApi } from "../../../src/platform/api/select";

const ORIGINAL = process.env.EXPO_PUBLIC_API_MODE;
afterEach(() => {
  process.env.EXPO_PUBLIC_API_MODE = ORIGINAL;
  delete (globalThis as { __micoldMock?: unknown }).__micoldMock;
});

function sources(dir: string): string[] {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const p = path.join(dir, e.name);
    return e.isDirectory() ? sources(p) : /\.tsx?$/.test(e.name) ? [p] : [];
  });
}

describe("selectApi", () => {
  it("selects the mock in mock mode and exposes its control hook", async () => {
    process.env.EXPO_PUBLIC_API_MODE = "mock";
    const api = selectApi();
    expect((await api.orchestrator.getSnapshot()).sessions).toHaveLength(64);
    expect((globalThis as { __micoldMock?: unknown }).__micoldMock).toBeDefined();
  });

  it("selects the real client in real mode, which connects to the configured address only once signed in, never the mock", async () => {
    const urls: string[] = [];
    class FakeSocket {
      constructor(url: string) {
        urls.push(url);
      }
      send() {}
      close() {}
    }
    const original = globalThis.WebSocket;
    const originalFetch = globalThis.fetch;
    globalThis.WebSocket = FakeSocket as unknown as typeof WebSocket;
    globalThis.fetch = (async () => ({ ok: true, json: async () => ({ access_token: "t", expires_in: 900 }) })) as unknown as typeof fetch;
    const url = process.env.EXPO_PUBLIC_ORCHESTRATOR_URL;
    try {
      process.env.EXPO_PUBLIC_API_MODE = "real";
      delete process.env.EXPO_PUBLIC_ORCHESTRATOR_URL;
      const api = selectApi();
      expect(api.orchestrator.connection.get()).toEqual({ kind: "connecting" });
      // No token yet: nothing is opened, so no socket sits unauthenticated (#1733, FR-002).
      expect(urls).toEqual([]);
      window.history.pushState({}, "", "/?link=abc");
      await api.auth.signIn("local");
      expect(urls).toEqual(["ws://127.0.0.1:8730/api/ws"]);
      expect(window.location.search).toBe("");
      process.env.EXPO_PUBLIC_ORCHESTRATOR_URL = "ws://example.test:9/api/ws";
      const other = selectApi();
      window.history.pushState({}, "", "/?link=abc");
      await other.auth.signIn("local");
      expect(urls).toEqual(["ws://127.0.0.1:8730/api/ws", "ws://example.test:9/api/ws"]);
      expect((globalThis as { __micoldMock?: unknown }).__micoldMock).toBeUndefined();
    } finally {
      globalThis.WebSocket = original;
      globalThis.fetch = originalFetch;
      if (url === undefined) delete process.env.EXPO_PUBLIC_ORCHESTRATOR_URL;
      else process.env.EXPO_PUBLIC_ORCHESTRATOR_URL = url;
    }
  });

  it("is the only app module that names the mock or a socket", () => {
    const root = path.join(__dirname, "../../..");
    const offenders = [...sources(path.join(root, "app")), ...sources(path.join(root, "src"))]
      .filter((f) => !f.endsWith(path.join("src", "platform", "api", "select.ts")))
      .filter((f) => /@micold\/protocol\/mock|protocol\/src|WebSocket/.test(fs.readFileSync(f, "utf8")))
      .map((f) => path.relative(root, f));
    expect(offenders).toEqual([]);
  });
});
