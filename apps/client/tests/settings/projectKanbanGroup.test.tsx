// #2814 US6 (T009): the project card's board limits: own values and the installation's defaults, a
// value outside its range stopped here and refused by the orchestrator, "use the default" per field.
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { localeStore } from "../../src/i18n/localeStore";
import { openSettings } from "../support/settings";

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
    expect(hint("plan")).toHaveTextContent("1 to 100. Now: 3");
    expect(hint("fast_path_label")).toHaveTextContent("Now: fast-path");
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
    expect(hint("plan")).toHaveTextContent("1 to 100. Now: 1");
    expect(screen.getByTestId(`kanban-saved-${APP}`)).toBeOnTheScreen();
    await press(`kanban-default-plan-${APP}`);
    await press(save);
    expect((await board(mock)).own).toEqual({ limits: {}, rules: { return_overflow: 0, fast_path_label: "small" } });
    expect(hint("plan")).toHaveTextContent("1 to 100. Now: 3");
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
