// #2261 T005 (FR-010): the mock orchestrator sets, clears and keeps a project's git author as the real one does.
import { createMockApi } from "@micold/protocol/mock";

const APP = "remote:github.com/acme-org/app";
const author = (list: Awaited<ReturnType<ReturnType<typeof createMockApi>["api"]["orchestrator"]["listProjectRegistry"]>>) => list.find((p) => p.identity === APP)?.gitIdentity;

it("sets, keeps (absent) and clears (null) gitIdentity", async () => {
  const { orchestrator } = createMockApi().api;
  expect(author(await orchestrator.listProjectRegistry())).toBeNull();
  expect(author(await orchestrator.updateProject(APP, { gitIdentity: { name: "Ada", email: "ada@example.org" } }))).toEqual({ name: "Ada", email: "ada@example.org" });
  expect(author(await orchestrator.updateProject(APP, { envAllowlist: ["X"] }))).toEqual({ name: "Ada", email: "ada@example.org" });
  expect(author(await orchestrator.updateProject(APP, { gitIdentity: null }))).toBeNull();
});
