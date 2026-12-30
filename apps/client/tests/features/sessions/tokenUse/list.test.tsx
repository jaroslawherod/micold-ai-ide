// The page Token use of a project and a coordinator (#3141, contracts/ui.md 1, 3, 9): the period, the
// sortable list of tasks and sessions, a coordinator's parts, and what stands beside the total.
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import en from "../../../../src/i18n/en.json";
import pl from "../../../../src/i18n/pl.json";
import { APP, COORDINATOR, PROJECT, settle, show } from "./render";

const press = (node: unknown) => act(async () => void fireEvent.press(node as never));
const rows = () => screen.getAllByTestId(/^token-use-(task|session)-use-/).map((n) => n.props.testID as string);
const ENTRY_LINE = "An entry belongs to the day it began; its figures are whole, also where they go on after the period.";

describe("Token use: a project", () => {
  it("asks for the period it is given and offers the four", async () => {
    const { asked, onPeriod } = await show(PROJECT, { period: "d7" });
    expect(asked).toHaveBeenCalledWith(PROJECT, "d7");
    await press(screen.getByRole("button", { name: "Period: Last 7 days" }));
    await settle();
    for (const p of ["d7", "d30", "d90", "all"]) expect(screen.getByTestId(`token-use-period-${p}`)).toBeTruthy();
    await press(screen.getByTestId("token-use-period-d90"));
    expect(onPeriod).toHaveBeenCalledWith("d90");
  });

  it("names the project and lists its tasks and sessions, the largest first", async () => {
    await show(PROJECT);
    expect(screen.getByTestId("token-use-title")).toHaveTextContent("Token use: app");
    expect(rows()).toEqual(["token-use-task-use-task-1", "token-use-task-use-task-2", "token-use-task-use-task-3", "token-use-session-use-loose-1"]);
    expect(screen.getByTestId("token-use-session-use-loose-1")).toHaveTextContent(/Without a task/);
  });

  it.each([
    ["started", ["use-loose-1", "use-task-3", "use-task-2", "use-task-1"]],
    ["plan", ["use-task-2", "use-task-1", "use-task-3", "use-loose-1"]],
    ["ci_fixes", ["use-task-1", "use-task-2", "use-task-3", "use-loose-1"]],
  ])("orders the rows by %s", async (sort, ids) => {
    await show(PROJECT, { sort });
    expect(rows().map((r) => r.replace(/^token-use-(task|session)-/, ""))).toEqual(ids);
  });

  it("asks for a sorting by each column, and a row opens its page", async () => {
    const { onSort, onOpen } = await show(PROJECT);
    for (const [column, sort] of [["Started", "started"], ["Total", "total"], ["Plan", "plan"], ["CI", "ci"]] as const) {
      await press(screen.getByRole("button", { name: `Sort by ${column}` }));
      expect(onSort).toHaveBeenLastCalledWith(sort);
    }
    await press(screen.getByRole("link", { name: "Fix the login" }));
    expect(onOpen).toHaveBeenCalledWith({ kind: "task", id: "use-task-1" });
  });

  it("says one line where there is no row", async () => {
    await show(PROJECT, {}, (v) => ({ ...v, rows: [] }));
    expect(screen.getByText("No task or session has token use here.")).toBeTruthy();
  });

  it("puts the coordinators beside the total, with a link to each", async () => {
    const { onOpen } = await show(PROJECT);
    const beside = within(screen.getByTestId("token-use-beside"));
    expect(beside.getByText(/Its coordinators used .* tokens, not part of this total\./)).toBeTruthy();
    await press(beside.getByRole("link", { name: "Removed coordinator" }));
    expect(onOpen).toHaveBeenCalledWith({ kind: "coordinator", id: "use-removed" });
  });

  it("says where an entry of a period belongs, above both lists", async () => {
    await show(PROJECT);
    expect(within(screen.getByTestId("token-use-tools")).getByText(ENTRY_LINE)).toBeTruthy();
    expect(within(screen.getByTestId("token-use-measures")).getByText(ENTRY_LINE)).toBeTruthy();
    expect(within(screen.getByTestId("token-use-sources")).getByText("Project harness")).toBeTruthy();
  });
});

describe("Token use: a coordinator", () => {
  it("shows its parts with their turns and calls the harness Harness", async () => {
    await show(COORDINATOR);
    const parts = within(screen.getByTestId("token-use-parts"));
    expect(parts.getAllByText("Turns").length).toBeGreaterThan(0);
    expect(screen.getByTestId("token-use-part-user")).toHaveTextContent(/The user/);
    expect(screen.getByTestId("token-use-part-worker_reports")).toHaveTextContent(/Worker reports.*12/);
    expect(within(screen.getByTestId("token-use-source-harness")).getByText("Harness")).toBeTruthy();
    expect(screen.queryByText("Project harness")).toBeNull();
    expect(screen.getByTestId("token-use-removed")).toBeTruthy();
  });

  it("lists its sessions and, apart, the tasks it handed out", async () => {
    const { onOpen } = await show(COORDINATOR);
    expect(rows()).toEqual(["token-use-session-use-coordinator-1", "token-use-session-use-coordinator-2", "token-use-task-use-task-1", "token-use-task-use-task-2"]);
    expect(screen.getByText("Tasks it handed out")).toBeTruthy();
    expect(screen.getByTestId("token-use-beside")).toHaveTextContent(/Tasks it handed out: .* tokens, not part of this total\./);
    expect(within(screen.getByTestId("token-use-beside")).getByRole("link", { name: "Show them" })).toBeTruthy();
    await press(screen.getByRole("link", { name: "Token use dashboard" }));
    expect(onOpen).toHaveBeenCalledWith({ kind: "task", id: "use-task-2" });
  });

  it("says where an entry of a period belongs", async () => {
    await show(COORDINATOR);
    expect(screen.getAllByText(ENTRY_LINE)).toHaveLength(2);
  });
});

describe("Token use: a task and a session", () => {
  it.each([
    ["task", "use-task-1"],
    ["session", "use-loose-1"],
  ] as const)("a %s has no period, no line on entries and nothing beside", async (kind, id) => {
    await show({ kind, id });
    expect(screen.getByTestId("token-use-total")).toBeTruthy();
    expect(screen.queryByTestId("token-use-period")).toBeNull();
    expect(screen.queryByText(ENTRY_LINE)).toBeNull();
    expect(screen.queryByTestId("token-use-beside")).toBeNull();
  });

  it("a task leads to the coordinator that handed it out", async () => {
    const { onOpen } = await show({ kind: "task", id: "use-task-1" }, {}, (v) => ({ ...v, coordinators: [{ id: "c-1", name: "release" }] }));
    expect(screen.getByTestId("token-use-handed-by")).toHaveTextContent(/Handed out by/);
    await press(screen.getByRole("link", { name: "release" }));
    expect(onOpen).toHaveBeenCalledWith({ kind: "coordinator", id: "c-1" });
  });
});

const asCoordinators = (v: import("@micold/protocol").TokenUseView) => ({ ...v, parts: v.parts.map((p, i) => ({ ...p, part: i === 0 ? "user" : "worker_reports", round: null })) });

describe("Token use: a coordinator's session", () => {
  it("is shown as a coordinator's, with its turns and no CI rounds", async () => {
    await show({ kind: "session", id: "use-coordinator-1" }, {}, asCoordinators);
    expect(within(screen.getByTestId("token-use-parts")).getAllByText("Turns").length).toBeGreaterThan(0);
    expect(within(screen.getByTestId("token-use-source-harness")).getByText("Harness")).toBeTruthy();
    expect(screen.queryByTestId("token-use-rounds")).toBeNull();
  });
});

describe("Token use: a sorting that a table lacks", () => {
  it("orders that table by total", async () => {
    // The two sessions, the smaller first: neither has the part "plan" of the tasks' table.
    await show(COORDINATOR, { sort: "plan" }, (v) => ({ ...v, rows: [...v.rows].sort((a, b) => a.figures.total - b.figures.total) }));
    const sessions = rows().filter((r) => r.startsWith("token-use-session-"));
    expect(sessions).toEqual(["token-use-session-use-coordinator-1", "token-use-session-use-coordinator-2"]);
  });
});

describe("Token use: what stands beside", () => {
  it("is shown where the subject used nothing itself", async () => {
    await show(COORDINATOR, {}, (v) => ({ ...v, total: { ...v.total, total: 0 }, parts: [], rows: v.rows.filter((r) => r.kind === "task"), nothing: null }));
    expect(screen.getByTestId("token-use-beside")).toBeTruthy();
    expect(rows()).toEqual(["token-use-task-use-task-1", "token-use-task-use-task-2"]);
  });

  it("is read by its whole number where it is written compact", async () => {
    await show(PROJECT, {}, (v) => ({ ...v, beside: { ...v.total, total: 12_400_000 } }));
    const line = within(screen.getByTestId("token-use-beside")).getByText(/12\.4M/);
    expect(line.props.accessibilityLabel).toContain("12,400,000");
  });
});

it("the period and the list have their words in both catalogues", () => {
  for (const key of ["tokenUse.period.week", "tokenUse.period.all", "tokenUse.tasksAndSessions", "tokenUse.withoutTask", "tokenUse.showThem", "tokenUse.entryLine", "tokenUse.measures"]) {
    expect(Object.keys(en)).toContain(key);
    expect(Object.keys(pl)).toContain(key);
  }
  expect(APP).toContain("acme-org");
});
