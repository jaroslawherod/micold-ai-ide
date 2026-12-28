// #2175 M16 T116a (US12, FR-037, FR-038): the orchestrator's upstream credentials section: add (value
// cleared, never shown), a refusal that keeps what was typed, replace, mapping a project, removal.
import { act, fireEvent, screen } from "@testing-library/react-native";
import { localeStore } from "../../../src/i18n/localeStore";
import { createMockApi } from "@micold/protocol/mock";
import { checkRead } from "../../support/reads";
import { openSettings } from "../../support/settings";

jest.setTimeout(20_000);
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const type = (label: string, text: string) => act(async () => fireEvent.changeText(screen.getByLabelText(label), text));

async function addUpstream(name: string, url: string, value: string) {
  await type("Upstream name", name);
  await type("Upstream URL", url);
  await type("Upstream value", value);
  await press(screen.getByRole("button", { name: "Add upstream credential" }));
}

describe("orchestrator upstream credentials (#2175)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("adds a credential, clears the value and never shows it", async () => {
    const mock = await openSettings();
    expect(screen.getByText("No upstream credentials yet.")).toBeTruthy();
    expect(screen.getByTestId("settings-orchestrator-upstreams-security")).toHaveTextContent(/only the orchestrator's own user can read/);
    await addUpstream("metrics", "https://mcp.example.com/mcp", "upstream-secret-1");
    expect(screen.getByTestId("orchestrator-upstream-metrics")).toHaveTextContent(/metrics · https:\/\/mcp.example.com\/mcp · Authorization: Bearer · Saved/);
    expect(screen.getByLabelText("Upstream value").props.value).toBe("");
    expect(screen.getByLabelText("Upstream name").props.value).toBe("");
    expect(JSON.stringify(screen.toJSON())).not.toContain("upstream-secret-1");
    expect((await mock.api.orchestrator.listUpstreamCredentials()).map((u) => u.name)).toEqual(["metrics"]);
  });

  it("refuses a bad URL and a duplicate name in words and keeps what was typed", async () => {
    await openSettings();
    await addUpstream("metrics", "http://example.com/mcp", "v1");
    expect(screen.getByRole("alert")).toHaveTextContent(/A URL is https/);
    expect(screen.getByLabelText("Upstream name").props.value).toBe("metrics");
    await type("Upstream URL", "https://mcp.example.com/mcp");
    await press(screen.getByRole("button", { name: "Add upstream credential" }));
    await addUpstream("metrics", "https://mcp.example.com/mcp", "v2");
    expect(screen.getByRole("alert")).toHaveTextContent("An upstream credential of this name already exists.");
    expect(screen.getAllByTestId("orchestrator-upstream-metrics")).toHaveLength(1);
  });

  it("replaces a value without showing it, maps a project and removes the credential", async () => {
    const mock = await openSettings();
    await addUpstream("metrics", "https://mcp.example.com/mcp", "v1");
    const replace = jest.spyOn(mock.api.orchestrator, "replaceUpstreamCredential");
    await press(screen.getByRole("button", { name: "Replace upstream metrics" }));
    await type("New value for upstream metrics", "upstream-secret-new");
    await press(screen.getByRole("button", { name: "Save upstream metrics" }));
    expect(replace).toHaveBeenCalledWith("metrics", { value: "upstream-secret-new" });
    expect(JSON.stringify(screen.toJSON())).not.toContain("upstream-secret-new");

    await press(await screen.findByRole("button", { name: "Use upstream metrics for app" }));
    expect(screen.getByTestId("orchestrator-upstream-metrics")).toHaveTextContent(/Used by: remote:github.com\/acme-org\/app/);
    await press(screen.getByRole("button", { name: "Stop using upstream metrics for app" }));
    expect(screen.getByTestId("orchestrator-upstream-metrics")).not.toHaveTextContent(/Used by/);

    await press(screen.getByRole("button", { name: "Remove upstream metrics" }));
    expect(screen.queryByTestId("orchestrator-upstream-metrics")).toBeNull();
    expect(screen.getByText("No upstream credentials yet.")).toBeTruthy();
  });
});

// #3109 (FR-007, FR-008).
describe("the wait for the upstream credentials and its failure", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("show in place of the list", async () => {
    await checkRead({ section: "tokens", method: "listUpstreamCredentials", note: "settings-orchestrator-upstreams", name: "Upstream credentials for MCP tools", ready: () => screen.queryByText("No upstream credentials yet.") });
  });

  it("show in place of the projects they are for", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.addUpstreamCredential({ name: "metrics", url: "https://mcp.example.com/mcp", auth: { header: "Authorization", scheme: "Bearer" }, value: "v" });
    await checkRead({ mock, section: "tokens", method: "listProjectRegistry", note: "settings-orchestrator-upstream-projects", name: "Upstreams of each project", ready: () => screen.queryByRole("button", { name: "Use upstream metrics for app" }) });
  });
});
