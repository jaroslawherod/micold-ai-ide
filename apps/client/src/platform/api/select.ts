// The one place the mock and the socket are named (FR-004, FR-005, FR-013). Expo inlines
// `EXPO_PUBLIC_API_MODE` at build time: only `mock` selects the in-memory mock, which a production
// export (`real`, the default) folds away so `@micold/protocol/mock` never reaches the bundle (the
// bundle check proves it). The orchestrator address is `EXPO_PUBLIC_ORCHESTRATOR_URL` (FR-016), or `same-origin` (#3530).
import type { Api } from "@micold/protocol";
import { createRealApi } from "@micold/protocol/real";

/** The address for the configured value; `same-origin` is the page's own host, whose web server forwards to the orchestrator (#3530). */
export function orchestratorUrl(configured: string | undefined, page: { protocol: string; host: string } | undefined): string | undefined {
  if (configured !== "same-origin") return configured || undefined;
  return page && `${page.protocol === "https:" ? "wss" : "ws"}://${page.host}/api/ws`;
}

export function selectApi(): Api {
  if (process.env.EXPO_PUBLIC_API_MODE === "mock") {
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    const mock = require("@micold/protocol/mock") as typeof import("@micold/protocol/mock");
    const { api, control } = mock.createMockApi();
    // The Playwright harness drives the mock through this hook; it exists only in a mock build.
    (globalThis as { __micoldMock?: unknown }).__micoldMock = control;
    return api;
  }
  return createRealApi(orchestratorUrl(process.env.EXPO_PUBLIC_ORCHESTRATOR_URL, typeof window === "undefined" ? undefined : window.location));
}
