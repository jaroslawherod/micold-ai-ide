// #1951 R5: local mode serves the web client from the orchestrator's own origin, so with no
// `EXPO_PUBLIC_ORCHESTRATOR_URL` the page derives the API and auth addresses from `window.location`;
// a configured URL still wins.
import { DEFAULT_ORCHESTRATOR_URL, httpBase, orchestratorUrl } from "../src/real";

describe("local mode URL derivation", () => {
  it("derives ws://<host>/api/ws and <origin>/auth from an http page", () => {
    const url = orchestratorUrl(undefined, { protocol: "http:", host: "127.0.0.1:8737" });
    expect(url).toBe("ws://127.0.0.1:8737/api/ws");
    expect(`${httpBase(url)}/auth`).toBe("http://127.0.0.1:8737/auth");
  });

  it("uses wss for an https page", () => {
    expect(orchestratorUrl(undefined, { protocol: "https:", host: "micold.test" })).toBe("wss://micold.test/api/ws");
  });

  it("lets a configured URL win", () => {
    expect(orchestratorUrl("ws://example.test:9/api/ws", { protocol: "http:", host: "127.0.0.1:8737" })).toBe("ws://example.test:9/api/ws");
    expect(orchestratorUrl("", { protocol: "http:", host: "h:1" })).toBe("ws://h:1/api/ws");
  });

  it("falls back to the local stack's address with no page", () => {
    expect(orchestratorUrl(undefined, undefined)).toBe(DEFAULT_ORCHESTRATOR_URL);
    expect(orchestratorUrl(undefined, { protocol: "file:", host: "" })).toBe(DEFAULT_ORCHESTRATOR_URL);
  });
});
