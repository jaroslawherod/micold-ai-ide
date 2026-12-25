// #2277 M3 T032 (US4, FR-016 to FR-018): the project card's default prompt group shows the stored
// text and the limit, saves on its own button, names what a refusal found wrong and keeps the text,
// and clears it.
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { localeStore } from "../../../src/i18n/localeStore";
import { openSettings } from "../../support/settings";

jest.setTimeout(20_000);
const APP = "remote:github.com/acme-org/app";
const LABEL = "Default prompt of app";
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const type = (text: string) => act(async () => fireEvent.changeText(screen.getByLabelText(LABEL), text));
const value = () => screen.getByLabelText(LABEL).props.value as string;
const group = () => within(screen.getByTestId(`project-group-prompt-${APP}`));
const registry = async (mock: ReturnType<typeof createMockApi>) => (await mock.api.orchestrator.listProjectRegistry()).find((p) => p.identity === APP);

describe("project default prompt group (#2277 M3)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("is a titled group of the project's card, empty with the limit shown when none is set", async () => {
    await openSettings();
    expect(group().getAllByRole("header")[0]!.props.children).toBe("Default prompt");
    expect(value()).toBe("");
    expect(screen.getByTestId(`project-prompt-count-${APP}`)).toHaveTextContent("0 of 8000 characters");
  });

  it("shows the stored text and saves an edit on its own button", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.updateProject(APP, { defaultPrompt: "Fix {issue_title}" });
    await openSettings(mock);
    expect(value()).toBe("Fix {issue_title}");
    await type("Fix {issue_title} on {branch}");
    expect(screen.getByTestId(`project-prompt-count-${APP}`)).toHaveTextContent("29 of 8000 characters");
    await press(screen.getByRole("button", { name: "Save default prompt of app" }));
    expect((await registry(mock))?.defaultPrompt).toBe("Fix {issue_title} on {branch}");
    expect(screen.getByTestId(`project-prompt-saved-${APP}`)).toBeOnTheScreen();
  });

  it("names an unknown placeholder, says when the text is too long, keeps the text and stores nothing", async () => {
    const mock = createMockApi();
    await openSettings(mock);
    await type("Fix {nope}");
    await press(screen.getByRole("button", { name: "Save default prompt of app" }));
    expect(screen.getByTestId(`project-group-prompt-failure-${APP}`)).toHaveTextContent(/Unknown placeholder \{nope\}/);
    expect(value()).toBe("Fix {nope}");
    await type("x".repeat(8001));
    await press(screen.getByRole("button", { name: "Save default prompt of app" }));
    expect(screen.getByTestId(`project-group-prompt-failure-${APP}`)).toHaveTextContent(/longer than the limit/);
    expect((await registry(mock))?.defaultPrompt).toBeNull();
  });

  it("clears the stored prompt", async () => {
    const mock = createMockApi();
    await mock.api.orchestrator.updateProject(APP, { defaultPrompt: "Fix it" });
    await openSettings(mock);
    await press(screen.getByRole("button", { name: "Clear default prompt of app" }));
    expect((await registry(mock))?.defaultPrompt).toBeNull();
    expect(value()).toBe("");
  });
});
