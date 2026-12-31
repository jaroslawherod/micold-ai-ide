// #3247 T012: the settings view of a coordinator, and the confirmation before merges go without approval.
import { act, fireEvent, screen, waitFor } from "@testing-library/react-native";
import { ApiError, type CallerRole } from "@micold/protocol";
import { confirmationOf } from "../../../src/features/coordination/settings/ApprovalConfirm";
import en from "../../../src/i18n/en.json";
import { localeStore } from "../../../src/i18n/localeStore";
import { openDesk, press, PROJECT, push, taskRow, withCoordinators, type Mock } from "./desk/support";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1440, height: 900, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
});

/** The settings view of coordinator "alpha", after `seed` changed what the mock holds. */
async function view(seed: (mock: Mock, id: string) => Promise<unknown> = async () => {}, role: CallerRole = "owner") {
  const { mock, ids } = await withCoordinators("alpha");
  const id = ids.alpha!;
  await seed(mock, id);
  mock.control.setRole(role);
  await openDesk(mock, { id, view: "settings" });
  return { mock, id };
}

const option = (value: string) => screen.getByTestId(`coordinator-approval-${value}`);
const checked = () => ["default", "required", "not_required"].find((v) => option(v).props.accessibilityState.checked);
const stored = async (mock: Mock) => (await mock.api.orchestrator.listCoordinators())[0]!.settings?.approval.value ?? null;
/** A second registry project. */
const otherProject = async (mock: Mock) => {
  const identity = "remote:github.com/acme-org/web";
  await mock.api.orchestrator.updateProject(identity, { defaultBranch: "main" });
  return identity;
};
const pending = () => new Promise<never>(() => {});

/** A coordinator of one project with a task in review and no checks counting as green. */
const reviewing = async (mock: Mock, id: string) => {
  await mock.api.orchestrator.updateProject(PROJECT, { kanban: { rules: { no_checks_green: true } } });
  await push(mock, { type: "task", value: taskRow(id, "t1", { phase: "review_ship" }) });
};

describe("the way to the view", () => {
  it("is in the desk's menu, and the back button leaves it", async () => {
    const { mock, ids } = await withCoordinators("alpha");
    await openDesk(mock, { id: ids.alpha! });
    await press("desk-menu");
    await press("desk-open-settings");
    await openDesk(mock, { id: ids.alpha!, view: "settings" });
    expect(screen.getAllByTestId("coordinator-settings").length).toBeGreaterThan(0);
    expect(screen.getAllByTestId("desk-view-back").length).toBeGreaterThan(0);
  });
});

describe("the approval before a merge", () => {
  it("offers required, not required and Default with the value it stands for, and says the source", async () => {
    await view();
    expect(option("required")).toHaveTextContent(en["coordinatorSettings.approval.required"]);
    expect(option("not_required")).toHaveTextContent(en["coordinatorSettings.approval.notRequired"]);
    expect(option("default")).toHaveTextContent("Default (Required)");
    expect(checked()).toBe("default");
    expect(screen.getByTestId("coordinator-approval-source")).toHaveTextContent(en["coordinatorSettings.source.project"]);
  });

  it("says Default (per project) where the projects differ", async () => {
    await view(async (mock, id) => {
      const other = await otherProject(mock);
      await mock.api.orchestrator.setCoordinatorProjects(id, [PROJECT, other]);
      await mock.api.orchestrator.updateProject(other, { requireApproval: false });
    });
    expect(option("default")).toHaveTextContent(en["coordinatorSettings.default.perProject"]);
  });

  it("says where a value of the coordinator comes from", async () => {
    await view((mock, id) => mock.api.orchestrator.setCoordinatorSetting(id, { setting: "approval", value: "required" }));
    expect(checked()).toBe("required");
    expect(screen.getByTestId("coordinator-approval-source")).toHaveTextContent(en["coordinatorSettings.source.coordinator"]);
  });

  it("says that no project is selected", async () => {
    await view((mock, id) => mock.api.orchestrator.setCoordinatorProjects(id, []));
    expect(screen.getByTestId("coordinator-approval-source")).toHaveTextContent(en["coordinatorSettings.noProjects"]);
    expect(option("default")).toHaveTextContent("Default");
  });

  it("is disabled for an operator, who is told why", async () => {
    await view(undefined, "operator");
    for (const value of ["default", "required", "not_required"]) expect(option(value).props.accessibilityState.disabled).toBe(true);
    expect(screen.getByTestId("coordinator-approval-reason")).toHaveTextContent(en["refusal.coordinator.ownerOnly"]);
  });

  it("saves a choice that needs no confirmation at once", async () => {
    const { mock } = await view();
    await press("coordinator-approval-required");
    expect(screen.queryByTestId("approval-confirm")).toBeNull();
    expect(await stored(mock)).toBe("required");
    expect(checked()).toBe("required");
  });

  it("asks before merges go without approval, with the server's lists, and saves nothing until confirmed", async () => {
    const { mock, id } = await view(reviewing);
    const save = jest.spyOn(mock.api.orchestrator, "setCoordinatorSetting");
    await press("coordinator-approval-not_required");
    expect(screen.getByTestId("approval-confirm-projects")).toHaveTextContent("app", { exact: false });
    expect(screen.getByTestId("approval-confirm-tasks")).toHaveTextContent("task t1", { exact: false });
    expect(screen.getByTestId("approval-confirm-no-checks")).toHaveTextContent("app", { exact: false });
    expect(save).not.toHaveBeenCalled();
    await press("approval-confirm-cancel");
    expect(save).not.toHaveBeenCalled();
    expect(checked()).toBe("default");
    await press("coordinator-approval-not_required");
    await press("approval-confirm-confirm");
    expect(save).toHaveBeenCalledWith(id, { setting: "approval", value: "not_required" }, { projects: [PROJECT], tasks: ["t1"] });
    expect(await stored(mock)).toBe("not_required");
    expect(screen.queryByTestId("approval-confirm")).toBeNull();
    expect(checked()).toBe("not_required");
  });

  it("shows a notice and the new lists when the confirmation is outdated", async () => {
    const { mock, id } = await view();
    await press("coordinator-approval-not_required");
    expect(screen.queryByTestId("approval-confirm-notice")).toBeNull();
    const other = await otherProject(mock);
    await act(async () => void (await mock.api.orchestrator.setCoordinatorProjects(id, [PROJECT, other])));
    const before = screen.getByTestId("approval-confirm-projects");
    expect(before.children).toHaveLength(2);
    await press("approval-confirm-confirm");
    expect(screen.getByTestId("approval-confirm-notice")).toHaveTextContent(en["approvalConfirm.outdated"]);
    expect(screen.getByTestId("approval-confirm-projects").children).toHaveLength(3);
    expect(await stored(mock)).toBeNull();
    await press("approval-confirm-confirm");
    expect(await stored(mock)).toBe("not_required");
  });

  it("returns to the stored value when a save fails, and says why", async () => {
    const { mock } = await view();
    jest.spyOn(mock.api.orchestrator, "setCoordinatorSetting").mockRejectedValueOnce(new ApiError("internal"));
    await press("coordinator-approval-required");
    expect(checked()).toBe("default");
    expect(screen.getByTestId("coordinator-approval-failure")).toBeTruthy();
  });

  it("takes no other choice while the preview loads", async () => {
    const { mock } = await view();
    jest.spyOn(mock.api.orchestrator, "previewApproval").mockReturnValueOnce(pending());
    await press("coordinator-approval-not_required");
    expect(screen.getByTestId("coordinator-approval-checking")).toBeTruthy();
    expect(option("required").props.accessibilityState.disabled).toBe(true);
    expect(screen.queryByTestId("approval-confirm")).toBeNull();
  });

  it("says that the preview failed, and saves nothing", async () => {
    const { mock } = await view();
    const save = jest.spyOn(mock.api.orchestrator, "setCoordinatorSetting");
    jest.spyOn(mock.api.orchestrator, "previewApproval").mockRejectedValueOnce(new ApiError("internal"));
    await press("coordinator-approval-not_required");
    expect(screen.getByTestId("coordinator-approval-failure")).toBeTruthy();
    expect(save).not.toHaveBeenCalled();
  });
});

describe("what moved from the details panel", () => {
  it("has the switch with the source of its value", async () => {
    await view();
    expect(screen.getByTestId("coordinator-auto-fix").props.value).toBe(true);
    expect(screen.getByTestId("coordinator-auto-fix-source")).toHaveTextContent(en["coordinatorSettings.source.installation"]);
    await act(async () => void fireEvent(screen.getByTestId("coordinator-auto-fix"), "valueChange", false));
    expect(screen.getByTestId("coordinator-auto-fix-source")).toHaveTextContent(en["coordinatorSettings.source.coordinator"]);
  });

  it("sets what new workers run on, keeping the coordinator's own choices", async () => {
    const { mock, id } = await view((mock, id) => mock.api.orchestrator.setCoordinatorChoices(id, { model: "sonnet", effort: "high" }));
    const save = jest.spyOn(mock.api.orchestrator, "setCoordinatorChoices");
    expect(screen.getByTestId("coordinator-settings-worker-model-source")).toHaveTextContent(en["coordinatorSettings.model.default"]);
    await press("coordinator-settings-worker-model");
    await press("coordinator-settings-worker-model-opus");
    expect(save).toHaveBeenCalledWith(id, { model: "sonnet", effort: "high", worker_model: "opus", worker_effort: null });
    expect(screen.getByTestId("coordinator-settings-worker-model-source")).toHaveTextContent(en["coordinatorSettings.model.coordinator"]);
    expect(screen.getByTestId("coordinator-settings-worker-effort-source")).toHaveTextContent(en["coordinatorSettings.effort.default"]);
  });
});

describe("adding a project to a coordinator that merges without approval", () => {
  /** The edit dialog of such a coordinator, with a second project ticked. */
  async function adding(role: CallerRole = "owner") {
    const { mock, ids } = await withCoordinators("alpha");
    const id = ids.alpha!;
    const other = await otherProject(mock);
    const confirm = confirmationOf(await mock.api.orchestrator.previewApproval({ kind: "coordinator", coordinator: id, value: "not_required" }));
    await mock.api.orchestrator.setCoordinatorSetting(id, { setting: "approval", value: "not_required" }, confirm);
    mock.control.setRole(role);
    await openDesk(mock, { id });
    await press("desk-menu");
    await press("coordinator-edit");
    await waitFor(() => expect(screen.getByRole("checkbox", { name: /^web / })).toBeTruthy());
    await act(async () => void fireEvent.press(screen.getByRole("checkbox", { name: /^web / })));
    return { mock, id, other };
  }
  const selected = async (mock: Mock) => (await mock.api.orchestrator.listCoordinators())[0]!.projects;

  it("asks the owner first, naming the added project, and sends the confirmation", async () => {
    const { mock, id, other } = await adding();
    const save = jest.spyOn(mock.api.orchestrator, "setCoordinatorProjects");
    await press("new-coordinator-submit");
    expect(screen.getByTestId("approval-confirm-projects")).toHaveTextContent("web", { exact: false });
    expect(screen.getByTestId("approval-confirm-projects")).toHaveTextContent(en["approvalConfirm.addedProjects"], { exact: false });
    expect(save).not.toHaveBeenCalled();
    await press("approval-confirm-cancel");
    expect(screen.getByTestId("new-coordinator-dialog")).toBeTruthy();
    await press("new-coordinator-submit");
    await press("approval-confirm-confirm");
    expect(save).toHaveBeenCalledWith(id, [PROJECT, other].sort(), { projects: [other], tasks: [] });
    expect(await selected(mock)).toContain(other);
    expect(screen.queryByTestId("new-coordinator-dialog")).toBeNull();
    expect(screen.queryByTestId("approval-confirm")).toBeNull();
  });

  it("asks again with the new list when the save answers that the confirmation is outdated", async () => {
    const { mock, other } = await adding();
    const preview = await mock.api.orchestrator.previewApproval({ kind: "projects", coordinator: (await mock.api.orchestrator.listCoordinators())[0]!.id, projects: [PROJECT, other] });
    jest.spyOn(mock.api.orchestrator, "setCoordinatorProjects").mockResolvedValueOnce({ outcome: "confirmation_outdated", preview });
    await press("new-coordinator-submit");
    await press("approval-confirm-confirm");
    expect(screen.getByText(en["approvalConfirm.outdated"])).toBeTruthy();
    await press("approval-confirm-confirm");
    expect(await selected(mock)).toContain(other);
  });

  it("lets an operator save without asking, who then reads why it was refused", async () => {
    const { mock, other } = await adding("operator");
    const preview = jest.spyOn(mock.api.orchestrator, "previewApproval");
    await press("new-coordinator-submit");
    expect(preview).not.toHaveBeenCalled();
    expect(screen.queryByTestId("approval-confirm")).toBeNull();
    expect(screen.getByTestId("new-coordinator-failure")).toHaveTextContent(en["refusal.coordinator.ownerOnly"]);
    expect(await selected(mock)).not.toContain(other);
  });
});

// T022: the settings of one task, opened from its card.
describe("a task's settings", () => {
  const ISSUE = { repository: "acme-org/app", number: 7 };
  const choice = (value: string) => screen.getByTestId(`task-setting-approval-${value}`);
  const chosen = () => ["default", "required", "not_required"].find((v) => choice(v).props.accessibilityState.checked);
  const open = (task: string) => press(`task-settings-${task}`);
  const save = (mock: Mock, task: string, value: "required" | "not_required", tasks: string[] = []) =>
    act(async () => void (await mock.api.orchestrator.setTaskSetting(task, { setting: "approval", value }, { projects: [PROJECT], tasks })));

  /** The board of coordinator "alpha" with tasks `a` and `b` of one issue. */
  async function board(role: CallerRole = "owner") {
    const { mock, ids } = await withCoordinators("alpha");
    const id = ids.alpha!;
    mock.control.setRole(role);
    await openDesk(mock, { id });
    await press("coordinator-tab-kanban");
    await push(mock, { type: "task", value: taskRow(id, "a", { issue: ISSUE }) });
    await push(mock, { type: "task", value: taskRow(id, "b", { issue: ISSUE, position: 2 }) });
    return { mock, id };
  }
  const loosened = async (mock: Mock, id: string) => {
    const confirm = confirmationOf(await mock.api.orchestrator.previewApproval({ kind: "coordinator", coordinator: id, value: "not_required" }));
    await act(async () => void (await mock.api.orchestrator.setCoordinatorSetting(id, { setting: "approval", value: "not_required" }, confirm)));
  };

  it("opens from the card's Settings button, also for a queued task, and closes again", async () => {
    await board();
    expect(screen.queryByTestId("task-settings-dialog")).toBeNull();
    await open("a");
    expect(screen.getByTestId("task-settings-dialog")).toBeTruthy();
    expect(chosen()).toBe("default");
    expect(choice("default")).toHaveTextContent("Default (Required)");
    expect(screen.getByTestId("task-setting-approval-source")).toHaveTextContent(en["coordinatorSettings.source.project"]);
    expect(screen.getByTestId("task-auto-fix-a").props.value).toBe(true);
    await press("task-settings-close");
    expect(screen.queryByTestId("task-settings-dialog")).toBeNull();
  });

  it("stays open when the task's card moves to another column, and goes once the task ended", async () => {
    const { mock, id } = await board();
    await open("a");
    await push(mock, { type: "task", value: taskRow(id, "a", { issue: ISSUE, phase: "implement" }) });
    expect(screen.getByTestId("task-settings-dialog")).toBeTruthy();
    await push(mock, { type: "task", value: taskRow(id, "a", { issue: ISSUE, phase: "done" }) });
    expect(screen.queryByTestId("task-settings-dialog")).toBeNull();
  });

  it("is not offered on a task that ended, whose card says that it merged without approval", async () => {
    const { mock, id } = await board();
    await push(mock, { type: "task", value: taskRow(id, "c", { phase: "done", merged_without_approval: true }) });
    await act(async () => void fireEvent.press(screen.getByLabelText("Show Done")));
    expect(screen.queryByTestId("task-settings-c")).toBeNull();
    expect(screen.getByTestId("task-unapproved-c")).toHaveTextContent(en["board.mergedWithoutApproval"], { exact: false });
  });

  it("shows a linked required as required, with the task it comes from", async () => {
    const { mock } = await board();
    await save(mock, "a", "required");
    await open("b");
    expect(chosen()).toBe("required");
    expect(screen.getByTestId("task-setting-approval-source")).toHaveTextContent(en["task.settings.source.linkedTask"].replace("{name}", "task a"));
  });

  it("saves a choice that needs no confirmation at once", async () => {
    const { mock } = await board();
    const sent = jest.spyOn(mock.api.orchestrator, "setTaskSetting");
    await open("a");
    await press("task-setting-approval-required");
    expect(sent).toHaveBeenCalledWith("a", { setting: "approval", value: "required" }, undefined);
    expect(screen.queryByTestId("approval-confirm")).toBeNull();
    expect(chosen()).toBe("required");
  });

  it("asks before a required is lifted, naming the linked tasks and saying that later ones are not bound", async () => {
    const { mock, id } = await board();
    await loosened(mock, id);
    await save(mock, "a", "required");
    const sent = jest.spyOn(mock.api.orchestrator, "setTaskSetting");
    await open("b");
    await press("task-setting-approval-default");
    expect(screen.getByTestId("approval-confirm-body")).toHaveTextContent(en["task.settings.lift.body"]);
    expect(en["task.settings.lift.body"]).toMatch(/linked later are no longer bound/);
    expect(screen.getByTestId("approval-confirm-tasks")).toHaveTextContent("task a", { exact: false });
    expect(screen.getByTestId("approval-confirm-tasks")).toHaveTextContent("task b", { exact: false });
    expect(sent).not.toHaveBeenCalled();
    await press("approval-confirm-confirm");
    expect(sent).toHaveBeenCalledWith("b", { setting: "approval", value: null }, { projects: [PROJECT], tasks: ["a", "b"] });
    expect(screen.queryByTestId("approval-confirm")).toBeNull();
    expect(chosen()).toBe("default");
  });

  it("is disabled for an operator, who is told why", async () => {
    await board("operator");
    await open("a");
    for (const value of ["default", "required", "not_required"]) expect(choice(value).props.accessibilityState.disabled).toBe(true);
    expect(screen.getByTestId("task-setting-approval-reason")).toHaveTextContent(en["refusal.coordinator.ownerOnly"]);
    expect(screen.getByTestId("task-auto-fix-a").props.disabled).toBe(false);
  });

  it("marks on the card an approval that differs from the board's, with its source", async () => {
    const { mock } = await board();
    expect(screen.queryByTestId("task-approval-a")).toBeNull();
    await save(mock, "a", "not_required");
    expect(screen.getByTestId("task-approval-a")).toHaveTextContent(`${en["board.mergesWithoutApproval"]}. ${en["task.settings.source.task"]}`, { exact: false });
    expect(screen.queryByTestId("task-approval-b")).toBeNull();
  });

  it("marks on the card an auto-fix that differs from the coordinator's", async () => {
    const { mock, id } = await board();
    expect(screen.queryByTestId("task-auto-fix-mark-a")).toBeNull();
    await push(mock, { type: "task", value: taskRow(id, "a", { auto_fix: { value: "off", in_force: false } }) });
    expect(screen.getByTestId("task-auto-fix-mark-a")).toHaveTextContent(en["task.settings.autoFix.off"], { exact: false });
  });
});

// T030: the pace of a coordinator and of a task.
describe("the pace of a coordinator", () => {
  type Name = "max_ci_bounces" | "max_waiting_in_plan" | "review_reminder_hours";
  const field = (name: Name) => screen.getByTestId(`coordinator-${name}`);
  const type = (name: Name, text: string) => act(async () => void fireEvent.changeText(field(name), text));
  const enter = (name: Name) => act(async () => void fireEvent(field(name), "submitEditing"));
  const source = (name: string) => screen.getByTestId(`coordinator-${name}-source`);
  const held = async (mock: Mock, name: Name | "auto_start") => (await mock.api.orchestrator.listCoordinators())[0]!.settings?.[name]?.value ?? null;

  it("shows each number empty with its range, what Default stands for and the source", async () => {
    await view();
    for (const [name, range, fallback] of [["max_ci_bounces", "1 to 20.", "3"], ["max_waiting_in_plan", "1 to 100.", "1"], ["review_reminder_hours", "1 to 720.", "24"]] as const) {
      expect(field(name).props.value).toBe("");
      expect(screen.getByTestId(`coordinator-${name}-note`)).toHaveTextContent(range);
      expect(screen.getByTestId(`coordinator-${name}-default`)).toHaveTextContent(`Default (${fallback})`);
      expect(source(name)).toHaveTextContent(en["coordinatorSettings.source.installation"]);
    }
  });

  it("saves a number with Enter or its button, and Default removes it", async () => {
    const { mock } = await view();
    await type("max_ci_bounces", "5");
    await enter("max_ci_bounces");
    expect(await held(mock, "max_ci_bounces")).toBe(5);
    expect(source("max_ci_bounces")).toHaveTextContent(en["coordinatorSettings.source.coordinator"]);
    await type("review_reminder_hours", "4");
    await press("coordinator-review_reminder_hours-save");
    expect(await held(mock, "review_reminder_hours")).toBe(4);
    await press("coordinator-max_ci_bounces-default");
    expect(await held(mock, "max_ci_bounces")).toBeNull();
    expect(field("max_ci_bounces").props.value).toBe("");
  });

  it("says why a number outside its range is not saved", async () => {
    const { mock } = await view();
    const sent = jest.spyOn(mock.api.orchestrator, "setCoordinatorSetting");
    await type("max_ci_bounces", "21");
    await enter("max_ci_bounces");
    expect(screen.getByTestId("coordinator-max_ci_bounces-note")).toHaveTextContent("Enter a whole number from 1 to 20", { exact: false });
    expect(sent).not.toHaveBeenCalled();
  });

  it("shows the values per project where they differ", async () => {
    await view(async (mock, id) => {
      const other = await otherProject(mock);
      await mock.api.orchestrator.setCoordinatorProjects(id, [PROJECT, other]);
      await mock.api.orchestrator.updateProject(other, { kanban: { rules: { max_ci_bounces: 7 } } });
    });
    expect(screen.getByTestId("coordinator-max_ci_bounces-default")).toHaveTextContent(en["coordinatorSettings.default.perProject"]);
    expect(source("max_ci_bounces")).toHaveTextContent("web: 7.", { exact: false });
  });

  it("offers automatic start as On, Off and Default, and saves the choice", async () => {
    const { mock } = await view();
    const choice = (value: string) => screen.getByTestId(`coordinator-auto_start-${value}`);
    expect(choice("default")).toHaveTextContent("Default (Off)");
    await press("coordinator-auto_start-on");
    expect(choice("on").props.accessibilityState.checked).toBe(true);
    expect(await held(mock, "auto_start")).toBe(true);
    expect(source("auto_start")).toHaveTextContent(en["coordinatorSettings.source.coordinator"]);
    await press("coordinator-auto_start-default");
    expect(await held(mock, "auto_start")).toBeNull();
  });

  it("is changed by an operator and only read by a viewer", async () => {
    await view(undefined, "operator");
    expect(screen.getByTestId("coordinator-auto_start-on").props.accessibilityState.disabled).toBeFalsy();
    expect(field("max_ci_bounces").props.editable).not.toBe(false);
  });

  it("is disabled for a viewer", async () => {
    await view(undefined, "viewer");
    expect(screen.getByTestId("coordinator-auto_start-on").props.accessibilityState.disabled).toBe(true);
    expect(field("max_ci_bounces").props.editable).toBe(false);
  });
});

describe("a task's limit of failed attempts", () => {
  async function board() {
    const { mock, ids } = await withCoordinators("alpha");
    const id = ids.alpha!;
    await openDesk(mock, { id });
    await press("coordinator-tab-kanban");
    await push(mock, { type: "task", value: taskRow(id, "a", { phase: "ci", bounces: 1 }) });
    return { mock, id };
  }
  const limit = () => screen.getByTestId("task-setting-max_ci_bounces");
  const count = () => screen.getByTestId("task-bounces-a");

  it("is set and removed in the task's dialog, and the card counts against it", async () => {
    const { mock } = await board();
    const sent = jest.spyOn(mock.api.orchestrator, "setTaskSetting");
    expect(count()).toHaveTextContent(/1\/3$/);
    await press("task-settings-a");
    expect(screen.getByTestId("task-setting-max_ci_bounces-default")).toHaveTextContent("Default (3)");
    await act(async () => void fireEvent.changeText(limit(), "1"));
    await act(async () => void fireEvent(limit(), "submitEditing"));
    expect(sent).toHaveBeenCalledWith("a", { setting: "max_ci_bounces", value: 1 });
    expect(screen.getByTestId("task-setting-max_ci_bounces-source")).toHaveTextContent(en["task.settings.source.task"]);
    expect(count()).toHaveTextContent(/1\/1$/);
    await press("task-setting-max_ci_bounces-default");
    expect(count()).toHaveTextContent(/1\/3$/);
  });

  it("counts on the card against the task's limit, not the board's", async () => {
    const { mock, id } = await board();
    const approval = { in_force: "required" as const, source: { level: "installation" as const }, default: { in_force: "required" as const, source: { level: "installation" as const } } };
    const max_ci_bounces = { in_force: 8, source: { level: "coordinator" as const }, default: { in_force: 8, source: { level: "coordinator" as const } } };
    await push(mock, { type: "task", value: taskRow(id, "a", { phase: "ci", bounces: 1, settings: { approval, max_ci_bounces } }) });
    expect(count()).toHaveTextContent(/1\/8$/);
  });
});
