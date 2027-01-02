import { orchestratorUrl } from "../../src/platform/api/select";

describe("the orchestrator address (#3530)", () => {
  it("same-origin is the page's own host, wss for an https page", () => {
    expect(orchestratorUrl("same-origin", { protocol: "https:", host: "myhost.example.net" })).toBe("wss://myhost.example.net/api/ws");
    expect(orchestratorUrl("same-origin", { protocol: "http:", host: "127.0.0.1:8731" })).toBe("ws://127.0.0.1:8731/api/ws");
  });

  it("without a page (the static export) it is left to the default", () => {
    expect(orchestratorUrl("same-origin", undefined)).toBeUndefined();
  });

  it("any other value is used as it is, and none stays none", () => {
    expect(orchestratorUrl("ws://127.0.0.1:8730/api/ws", { protocol: "https:", host: "x" })).toBe("ws://127.0.0.1:8730/api/ws");
    expect(orchestratorUrl(undefined, undefined)).toBeUndefined();
    expect(orchestratorUrl("", undefined)).toBeUndefined();
  });
});
