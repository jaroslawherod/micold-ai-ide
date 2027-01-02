// #2814 US6 (T009): the project card's board limits: own values and the installation's defaults, a
// value outside its range stopped here and refused by the orchestrator, "use the default" per field.
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { localeStore } from "../../../src/i18n/localeStore";
import { openSettings } from "../../support/settings";

jest.setTimeout(20_000);
const APP = "remote:github.com/acme-org/app";
const press = (testID: string) => act(async () => fireEvent.press(screen.getByTestId(testID)));
const type = (name: string, text: string) => act(async () => fireEvent.changeText(screen.getByTestId(`kanban-${name}-${APP}`), text));
const value = (name: string) => screen.getByTestId(`kanban-${name}-${APP}`).props.value as string;
const hint = (name: string) => screen.getByTestId(`kanban-hint-${name}-${APP}`);
const save = `kanban-save-${APP}`;
const board = async (mock: ReturnType<typeof createMockApi>) => (await mock.api.orchestrator.getSnapshot()).projectBoards!.find((b) => b.project === APP)!;

describe("project board limits (#2814 US6)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows empty fields with the default that holds, and the cap the operator sets", async () => {
    await openSettings();
    expect(value("plan")).toBe("");
    expect(hint("plan")).toHaveTextContent("1 to 100. Global default: 3");
    expect(hint("fast_path_label")).toHaveTextContent("Global default: fast-path");
    expect(screen.getByText(/hold at most 8 items/)).toBeOnTheScreen();
    expect(screen.getByTestId(save)).toBeDisabled();
  });

  it("saves the project's own values and goes back to the default one field at a time", async () => {
    const mock = await openSettings();
    await type("plan", "1");
    await type("return_overflow", "0");
    await type("fast_path_label", " small ");
    await press(save);
    expect((await board(mock)).own).toEqual({ limits: { plan: 1 }, rules: { return_overflow: 0, fast_path_label: "small" } });
    expect(hint("plan")).toHaveTextContent("1 to 100. Overridden for this project: 1");
    expect(screen.getByTestId(`kanban-saved-${APP}`)).toBeOnTheScreen();
    await press(`kanban-default-plan-${APP}`);
    await press(save);
    expect((await board(mock)).own).toEqual({ limits: {}, rules: { return_overflow: 0, fast_path_label: "small" } });
    expect(hint("plan")).toHaveTextContent("1 to 100. Global default: 3");
  });

  const autoStart = () => screen.getByTestId(`kanban-auto_start-${APP}`);
  const flip = async (on: boolean) => await act(async () => void fireEvent(autoStart(), "valueChange", on));

  it("shows auto-start off and one waiting item until the project says otherwise (#2942)", async () => {
    await openSettings();
    expect(autoStart().props.value).toBe(false);
    expect(value("max_waiting_in_plan")).toBe("");
    expect(hint("max_waiting_in_plan")).toHaveTextContent("1 to 100. Global default: 1");
  });

  it("saves auto-start and the waiting limit, shows them again and goes back to the default (#2942)", async () => {
    const mock = await openSettings();
    await flip(true);
    await type("max_waiting_in_plan", "3");
    await press(save);
    expect((await board(mock)).own).toEqual({ limits: {}, rules: { auto_start: true, max_waiting_in_plan: 3 } });
    expect(autoStart().props.value).toBe(true);
    expect(value("max_waiting_in_plan")).toBe("3");
    // Another field's save keeps both.
    await type("plan", "5");
    await press(save);
    expect((await board(mock)).own.rules).toEqual({ auto_start: true, max_waiting_in_plan: 3 });
    await press(`kanban-default-auto_start-${APP}`);
    await press(save);
    expect((await board(mock)).own.rules).toEqual({ max_waiting_in_plan: 3 });
    expect(autoStart().props.value).toBe(false);
  });

  it("shows the global default of auto-start as soon as the project's own value is taken back (#3546)", async () => {
    for (const global of [true, false]) {
      const mock = createMockApi();
      const held = await board(mock);
      mock.control.pushBatch([{ kind: "upsert", entity: { type: "project-board", value: { ...held, auto_start_default: global } } }]);
      await openSettings(mock);
      await flip(!global);
      await press(save);
      expect(autoStart().props.value).toBe(!global);
      await press(`kanban-default-auto_start-${APP}`);
      expect(autoStart().props.value).toBe(global);
      await press(save);
      expect(autoStart().props.value).toBe(global);
      await screen.unmount();
    }
  });

  it("refuses a waiting limit out of range with the range (#2942)", async () => {
    await openSettings();
    for (const bad of ["0", "101"]) {
      await type("max_waiting_in_plan", bad);
      expect(hint("max_waiting_in_plan")).toHaveTextContent("Enter a whole number from 1 to 100, or leave it empty.");
      expect(screen.getByTestId(save)).toBeDisabled();
    }
  });

  it("says what is wrong with a value and sends nothing", async () => {
    const mock = await openSettings();
    for (const bad of ["0", "101", "1.5", "-1", "two"]) {
      await type("implement", bad);
      expect(hint("implement")).toHaveTextContent("Enter a whole number from 1 to 100, or leave it empty.");
      expect(screen.getByTestId(save)).toBeDisabled();
    }
    await type("implement", "");
    await type("fast_path_label", "x".repeat(51));
    expect(hint("fast_path_label")).toHaveTextContent("Enter at most 50 characters, or leave it empty.");
    expect((await board(mock)).own).toEqual({});
  });

  it("says when the orchestrator refuses, keeps the text", async () => {
    const mock = createMockApi();
    jest.spyOn(mock.api.orchestrator, "updateProject").mockRejectedValue(new ApiError("refused", "invalid_kanban"));
    await openSettings(mock);
    await type("ci", "4");
    await press(save);
    expect(screen.getByTestId(`project-group-kanban-failure-${APP}`)).toHaveTextContent(/A limit or a rule is outside its range/);
    expect(value("ci")).toBe("4");
  });

  it("follows a change made in another window", async () => {
    const mock = await openSettings();
    await act(async () => void (await mock.api.orchestrator.updateProject(APP, { kanban: { limits: { ci: 2 } } })));
    expect(value("ci")).toBe("2");
  });
});

describe("approval before a merge (#2814 US6 s6, FR-049)", () => {
  const task = (id: string, phase: "ci" | "review_ship", project = APP) => ({
    kind: "upsert" as const,
    entity: { type: "task" as const, value: { id, coordinator: "c1", title: `Task ${id}`, project, phase, phase_since: 1, holds_slot: true, position: 0 } },
  });
  const state = () => screen.getByTestId(`approval-state-${APP}`);
  const toggle = `approval-switch-${APP}`;
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("is on at first; switching it off names the items it would merge and asks", async () => {
    const mock = await openSettings();
    await act(async () => mock.control.pushBatch([task("a", "review_ship"), task("b", "review_ship"), task("c", "ci"), task("d", "review_ship", "remote:other")]));
    expect(state()).toHaveTextContent("Nothing merges before an owner approves it on the board.");
    await press(toggle);
    expect(screen.getByTestId("approval-dialog-body")).toHaveTextContent(/2 items are in Review and ship .*: Task a, Task b\./);
    expect(screen.getByTestId("approval-dialog-body")).not.toHaveTextContent(/without checks/);
    await press("approval-dialog-cancel");
    expect((await board(mock)).require_approval).toBe(true);
    await press(toggle);
    await press("approval-dialog-confirm");
    expect((await board(mock)).require_approval).toBe(false);
    expect(screen.queryByTestId("approval-dialog")).toBeNull();
    expect(state()).toHaveTextContent(/^Items merge without approval/);
    // Back on asks nothing: it merges less.
    await press(toggle);
    expect((await board(mock)).require_approval).toBe(true);
  });

  it("warns when pull requests without checks count as green", async () => {
    const mock = await openSettings();
    await act(async () => void (await mock.api.orchestrator.updateProject(APP, { kanban: { rules: { no_checks_green: true } } })));
    expect(screen.queryByTestId(`approval-no-checks-${APP}`)).toBeNull();
    await press(toggle);
    expect(screen.getByTestId("approval-dialog-body")).toHaveTextContent(/No item is in Review and ship now.*A pull request without checks counts as green here/);
    await press("approval-dialog-confirm");
    expect(screen.getByTestId(`approval-no-checks-${APP}`)).toHaveTextContent(/A pull request without checks counts as green here/);
    // The limits it was saved with stay.
    expect((await board(mock)).own).toEqual({ rules: { no_checks_green: true } });
  });

  it("is for the owner: an operator reads it with the reason", async () => {
    const mock = await openSettings();
    await press(toggle);
    await act(async () => mock.control.setRole("operator"));
    expect(screen.queryByTestId("approval-dialog")).toBeNull();
    expect(screen.getByTestId(toggle)).toBeDisabled();
    expect(screen.getByTestId(`approval-why-${APP}`)).toHaveTextContent("Only an owner can change this.");
    await expect(mock.api.orchestrator.updateProject(APP, { requireApproval: false })).rejects.toMatchObject({ code: "forbidden" });
  });

  it("does not ask again by itself after the question was taken away", async () => {
    const mock = await openSettings();
    const set = (requireApproval: boolean) => act(async () => void (await mock.api.orchestrator.updateProject(APP, { requireApproval })));
    // Another window switches it off, or the feed is faster than the answer.
    await press(toggle);
    await set(false);
    expect(screen.queryByTestId("approval-dialog")).toBeNull();
    await set(true);
    expect(screen.queryByTestId("approval-dialog")).toBeNull();
    // The owner is made an operator and an owner again.
    await press(toggle);
    expect(screen.getByTestId("approval-dialog")).toBeTruthy();
    await act(async () => mock.control.setRole("operator"));
    await act(async () => mock.control.setRole("owner"));
    expect(screen.queryByTestId("approval-dialog")).toBeNull();
  });

  it("names what the server's preview reaches, not what a coordinator's own value keeps waiting", async () => {
    const mock = await openSettings();
    await act(async () => mock.control.pushBatch([task("a", "review_ship"), task("b", "review_ship")]));
    const preview = jest.spyOn(mock.api.orchestrator, "previewApproval").mockResolvedValue({ projects: [APP], tasks: ["b"], no_checks_green: [], needs_confirm: true });
    await press(toggle);
    expect(preview).toHaveBeenCalledWith({ kind: "project", project: APP, required: false });
    expect(screen.getByTestId("approval-dialog-body")).toHaveTextContent(/1 item is in Review and ship .*: Task b\./);
    expect(screen.getByTestId("approval-dialog-body")).not.toHaveTextContent(/Task a/);
  });

  it("says it is the fallback, and names the coordinators that have their own", async () => {
    const mock = await openSettings();
    // #3499: nobody set it, so it says so; an owner's own choice, "required" too, says it is the project's.
    const source = () => screen.getByTestId(`approval-fallback-${APP}`);
    expect(source()).toHaveTextContent("Global default. A coordinator or a task may override it.");
    await act(async () => void (await mock.api.orchestrator.updateProject(APP, { requireApproval: true })));
    expect(source()).toHaveTextContent("Set for this project. A coordinator or a task may override it.");
    expect(screen.queryByTestId(`approval-overridden-${APP}`)).toBeNull();
    await act(async () => {
      for (const name of ["alpha", "beta"]) {
        const { id } = await mock.api.orchestrator.createCoordinator(name, [APP]);
        await mock.api.orchestrator.setCoordinatorSetting(id, { setting: "approval", value: "required" });
      }
    });
    expect(screen.getByTestId(`approval-overridden-${APP}`)).toHaveTextContent("Coordinators with their own setting: alpha, beta.");
  });

  it("says when the orchestrator refuses, in the dialog", async () => {
    const mock = await openSettings();
    jest.spyOn(mock.api.orchestrator, "updateProject").mockRejectedValue(new ApiError("forbidden"));
    await press(toggle);
    await press("approval-dialog-confirm");
    expect(screen.getByTestId("approval-dialog-failure")).toHaveTextContent(/\w{3}/);
    expect(state()).toHaveTextContent("Nothing merges before an owner approves it on the board.");
  });
});
