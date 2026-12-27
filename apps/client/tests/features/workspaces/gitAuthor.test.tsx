// #2261 T004 (US1, US2, FR-001, 002, 004, 005, 006, 007, 009; SC-003): a project's git author in
// Settings > orchestrator projects, in en and pl.
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { localeStore } from "../../../src/i18n/localeStore";
import { openSettings as openSections } from "../../support/settings";

jest.setTimeout(20_000);
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));
const type = (label: string, text: string) => act(async () => fireEvent.changeText(screen.getByLabelText(label), text));
const APP = "remote:github.com/acme-org/app";
const ADA = { name: "Ada Lovelace", email: "ada@example.org" };

async function open(withAuthor = false) {
  const mock = createMockApi();
  if (withAuthor) await mock.api.orchestrator.updateProject(APP, { gitIdentity: ADA });
  await openSections(mock);
  return { mock, update: jest.spyOn(mock.api.orchestrator, "updateProject") };
}
const has = (text: string) => new RegExp(text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
const row = () => screen.getByTestId(`orchestrator-project-${APP}`);
const save = () => press(screen.getByRole("button", { name: "Save git author for app" }));
const fill = async (name: string, email: string) => {
  await type("Git author name for app", name);
  await type("Git author email for app", email);
};

describe("project git author (#2261)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("says none is set, and has Clear disabled", async () => {
    await open();
    expect(row()).toHaveTextContent(has("No git author set"));
    expect(screen.getByRole("button", { name: "Clear git author for app" })).toBeDisabled();
  });

  it("shows the author and seeds the fields", async () => {
    await open(true);
    expect(row()).toHaveTextContent(has("Git author: Ada Lovelace <ada@example.org>"));
    expect(screen.getByLabelText("Git author name for app").props.value).toBe("Ada Lovelace");
    expect(screen.getByLabelText("Git author email for app").props.value).toBe("ada@example.org");
  });

  it("sets an author, trimmed, sending only the author", async () => {
    const { update } = await open();
    await fill("  Ada Lovelace ", " ada@example.org  ");
    await save();
    expect(update).toHaveBeenCalledTimes(1);
    expect(update).toHaveBeenLastCalledWith(APP, { gitIdentity: ADA });
    expect(row()).toHaveTextContent(has("Git author: Ada Lovelace <ada@example.org>"));
    expect(screen.getByRole("button", { name: "Clear git author for app" })).toBeEnabled();
  });

  it("resets padded fields to the trimmed saved values, also when the author is unchanged", async () => {
    await open(true);
    await fill("  Ada Lovelace ", " ada@example.org  ");
    await save();
    expect(screen.getByLabelText("Git author name for app").props.value).toBe("Ada Lovelace");
    expect(screen.getByLabelText("Git author email for app").props.value).toBe("ada@example.org");
  });

  it("shows the trimmed values once an author arrives after mount", async () => {
    await open();
    await fill(" Ada Lovelace ", " ada@example.org ");
    await save();
    expect(screen.getByLabelText("Git author name for app").props.value).toBe("Ada Lovelace");
    expect(screen.getByLabelText("Git author email for app").props.value).toBe("ada@example.org");
  });

  it("changes the email and keeps the name", async () => {
    const { update } = await open(true);
    await type("Git author email for app", "ada@lovelace.dev");
    await save();
    expect(update).toHaveBeenLastCalledWith(APP, { gitIdentity: { name: "Ada Lovelace", email: "ada@lovelace.dev" } });
    expect(row()).toHaveTextContent(has("Git author: Ada Lovelace <ada@lovelace.dev>"));
  });

  it("clears with the button, and the fields empty after the save", async () => {
    const { update } = await open(true);
    await press(screen.getByRole("button", { name: "Clear git author for app" }));
    expect(update).toHaveBeenLastCalledWith(APP, { gitIdentity: null });
    expect(row()).toHaveTextContent(has("No git author set"));
    expect(screen.getByLabelText("Git author name for app").props.value).toBe("");
    expect(screen.getByLabelText("Git author email for app").props.value).toBe("");
  });

  it("clears when both fields are emptied and saved", async () => {
    const { update } = await open(true);
    await fill("", "  ");
    await save();
    expect(update).toHaveBeenLastCalledWith(APP, { gitIdentity: null });
    expect(row()).toHaveTextContent(has("No git author set"));
  });

  it.each([
    ["", "ada@example.org", "Enter the author's name."],
    ["Ada", "", "Enter the author's email."],
    ["Ada", "ada", "Enter an email like name@example.org, without spaces."],
    ["Ada\u0007", "ada@example.org", "The name must not contain control characters."],
  ])("refuses %j / %j with %s and sends nothing", async (name, email, message) => {
    const { update } = await open();
    await fill(name, email);
    await save();
    expect(screen.getByRole("alert")).toHaveTextContent(message);
    expect(update).not.toHaveBeenCalled();
  });

  it("drops a field error on the next valid save", async () => {
    await open();
    await fill("Ada", "ada");
    await save();
    await fill("Ada", "ada@example.org");
    await save();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("keeps the typed text and shows a catalog message when the orchestrator refuses", async () => {
    const { update } = await open();
    update.mockRejectedValueOnce(new ApiError("refused", "invalid_identity"));
    await fill("Ada", "ada@example.org");
    await save();
    expect(screen.getByRole("alert")).toHaveTextContent(has("The request was refused."));
    expect(screen.queryByText(/invalid_identity/)).toBeNull();
    expect(screen.getByLabelText("Git author name for app").props.value).toBe("Ada");
    expect(screen.getByLabelText("Git author email for app").props.value).toBe("ada@example.org");
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open(true);
    expect(row()).toHaveTextContent(has("Autor gita: Ada Lovelace <ada@example.org>"));
    expect(screen.getByLabelText("Imię i nazwisko autora gita dla app")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Zapisz autora gita dla app" })).toBeTruthy();
  });
});
