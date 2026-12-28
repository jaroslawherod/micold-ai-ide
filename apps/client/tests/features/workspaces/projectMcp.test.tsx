// #2277 M4 T040 (US5, FR-019 to FR-023, SC-007): the project card's MCP servers group adds a server
// with a token (stored as an upstream credential mapped to the project), picks one already stored,
// replaces and removes, names a refusal and stores nothing then, clears the token field once saved,
// and never puts the token's value in the page.
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { localeStore } from "../../../src/i18n/localeStore";
import { checkRead } from "../../support/reads";
import { openSettings } from "../../support/settings";

jest.setTimeout(20_000);
const APP = "remote:github.com/acme-org/app";
const MARKER = "mcp-marker-7f3a9c";
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const type = (label: string, text: string) => act(async () => fireEvent.changeText(screen.getByLabelText(label), text));
const group = () => within(screen.getByTestId(`project-group-mcp-${APP}`));
const upstreams = (mock: ReturnType<typeof createMockApi>) => mock.api.orchestrator.listUpstreamCredentials();
const pageText = () => JSON.stringify(screen.toJSON());

async function addServer(name: string, url: string, token: string) {
  await type("MCP server name for app", name);
  await type("MCP server address for app", url);
  await type("MCP server token for app", token);
  await press(group().getByRole("button", { name: "Add MCP server to app" }));
}

describe("project MCP servers group (#2277 M4)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("adds a server with a token: mapped to the project, shown as saved, field cleared, value nowhere in the page", async () => {
    const mock = createMockApi();
    await openSettings(mock);
    expect(group().getByText("No MCP servers yet.")).toBeOnTheScreen();
    await addServer("docs", "https://mcp.example.com/docs", MARKER);
    const docs = (await upstreams(mock)).find((u) => u.name === "docs");
    expect(docs).toMatchObject({ url: "https://mcp.example.com/docs", saved: true, mappedProjects: [APP], auth: { header: "Authorization", scheme: "Bearer" } });
    expect(screen.getByTestId(`project-mcp-${APP}-docs`)).toHaveTextContent(/token saved/);
    expect(screen.getByLabelText("MCP server token for app").props.value).toBe("");
    expect(screen.getByTestId(`project-mcp-saved-${APP}`)).toBeOnTheScreen();
    expect(pageText()).not.toContain(MARKER);
  });

  it("picks a credential already stored for the orchestrator instead of a new token", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.addUpstreamCredential({ name: "search", url: "https://search.example.com/mcp", auth: { header: "Authorization", scheme: "Bearer" }, value: MARKER });
    await openSettings(mock);
    await press(group().getByRole("button", { name: "Use MCP server search for app" }));
    expect((await upstreams(mock)).find((u) => u.name === "search")?.mappedProjects).toEqual([APP]);
    expect(screen.getByTestId(`project-mcp-${APP}-search`)).toBeOnTheScreen();
  });

  it("replaces a token and clears its field", async () => {
    const mock = createMockApi();
    await openSettings(mock);
    await addServer("docs", "https://mcp.example.com/docs", "first-value");
    await press(group().getByRole("button", { name: "Replace token of docs for app" }));
    await type("New token for docs", MARKER);
    await press(group().getByRole("button", { name: "Save token of docs" }));
    expect(screen.queryByLabelText("New token for docs")).toBeNull();
    expect(pageText()).not.toContain(MARKER);
  });

  it("removes a server: its credential goes when no other project uses it, and stays when one does", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.addUpstreamCredential({ name: "shared", url: "https://shared.example.com/mcp", auth: { header: "Authorization", scheme: null }, value: "v" });
    await mock.api.orchestrator.mapProjectUpstreams("remote:github.com/acme-org/other", ["shared"]);
    await mock.api.orchestrator.mapProjectUpstreams(APP, ["shared"]);
    await openSettings(mock);
    await addServer("docs", "https://mcp.example.com/docs", "v");
    await press(group().getByRole("button", { name: "Remove MCP server docs from app" }));
    await press(group().getByRole("button", { name: "Remove MCP server shared from app" }));
    const list = await upstreams(mock);
    expect(list.map((u) => u.name)).toEqual(["shared"]);
    expect(list[0]!.mappedProjects).toEqual(["remote:github.com/acme-org/other"]);
    expect(group().getByText("No MCP servers yet.")).toBeOnTheScreen();
  });

  it("refuses an invalid address and a name taken orchestrator-wide, with a message and nothing stored", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.addUpstreamCredential({ name: "taken", url: "https://t.example.com/mcp", auth: { header: "Authorization", scheme: null }, value: "v" });
    await openSettings(mock);
    await addServer("docs", "ftp://mcp.example.com/docs", MARKER);
    expect(screen.getByTestId(`project-group-mcp-failure-${APP}`)).toHaveTextContent(/A URL is https/);
    await addServer("taken", "https://mcp.example.com/docs", MARKER);
    expect(screen.getByTestId(`project-group-mcp-failure-${APP}`)).toHaveTextContent(/unique orchestrator-wide/);
    expect((await upstreams(mock)).map((u) => u.name)).toEqual(["taken"]);
  });

  it("removes the stored credential again when mapping it to the project is refused", async () => {
    const mock = createMockApi();
    await openSettings(mock);
    const map = jest.spyOn(mock.api.orchestrator, "mapProjectUpstreams").mockRejectedValueOnce(new Error("forbidden"));
    await addServer("docs", "https://mcp.example.com/docs", "v");
    expect(map).toHaveBeenCalled();
    expect(screen.getByTestId(`project-group-mcp-failure-${APP}`)).toBeOnTheScreen();
    expect(await upstreams(mock)).toEqual([]);
  });
});

// #3109 (FR-007, FR-008).
it("shows an indicator while the servers are read, why they could not be, and asks again when it is opened again", async () => {
  localeStore.getState().setLocale("en");
  await checkRead({ section: "projects", method: "listUpstreamCredentials", note: `project-mcp-${APP}`, name: "MCP servers", ready: () => screen.queryByText("No MCP servers yet.") });
});
