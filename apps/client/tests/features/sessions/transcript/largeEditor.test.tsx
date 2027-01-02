// #2061 T233: the composer's large editor (plan.md *M6b design*): a modal copy of the draft.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { daemonId, sessionId } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { Composer } from "../../../../src/features/sessions/transcript/Composer";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";
import { pressEscape } from "../../../support/escape";

const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2]);

async function open(enabled = true) {
  const mock = createMockApi();
  const { view } = renderWithApi(
    <Composer daemon={daemonId("d1")} sessionId={sessionId("s1")} enabled={enabled} connected pickFiles={async () => [{ name: "a.png", bytes: PNG }]} />,
    mock,
  );
  await view;
}
const prompt = () => screen.getByLabelText("Prompt").props.value;
const editor = () => screen.getByTestId("large-editor-input");
const edit = (text: string) => act(async () => fireEvent.changeText(editor(), text));
const press = (id: string) => act(async () => fireEvent.press(screen.getByTestId(id)));
const key = (k: string, mods: { ctrlKey?: boolean; metaKey?: boolean } = {}) =>
  act(async () => fireEvent(editor(), "keyPress", { nativeEvent: { key: k, ...mods }, preventDefault: () => undefined }));

/** Opens the large editor from the indicator's menu (#3521). */
async function expand() {
  await press("composer-menu");
  await press("composer-menu-expand");
}

describe("large editor", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("opens on a copy of the draft and Done writes the edited text back", async () => {
    await open();
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "first line"));
    expect(screen.queryByTestId("large-editor-input")).toBeNull();
    await expand();
    expect(editor().props.value).toBe("first line");
    await edit("first line\nsecond line");
    expect(prompt()).toBe("first line");
    await press("large-editor-done");
    expect(screen.queryByTestId("large-editor-input")).toBeNull();
    expect(prompt()).toBe("first line\nsecond line");
  });

  it("Cancel drops the copy and leaves the draft as it was", async () => {
    await open();
    await act(async () => fireEvent.changeText(screen.getByLabelText("Prompt"), "keep me"));
    await expand();
    await edit("changed");
    await press("large-editor-cancel");
    expect(screen.queryByTestId("large-editor-input")).toBeNull();
    expect(prompt()).toBe("keep me");
  });

  it("Ctrl+Enter and Cmd+Enter are Done, Escape is Cancel, a plain Enter is neither", async () => {
    await open();
    await expand();
    await edit("a");
    await key("Enter");
    expect(screen.queryByTestId("large-editor-input")).not.toBeNull();
    await key("Enter", { ctrlKey: true });
    expect(prompt()).toBe("a");
    await expand();
    await edit("b");
    await key("Enter", { metaKey: true });
    expect(prompt()).toBe("b");
    await expand();
    await edit("c");
    // Escape goes through the overlay stack (2174 FR-009), not the field.
    await pressEscape();
    expect(screen.queryByTestId("large-editor-input")).toBeNull();
    expect(prompt()).toBe("b");
  });

  it("is text only: pictures stay attached and are not shown in it", async () => {
    await open();
    await press("composer-attach");
    await act(async () => {
      for (let i = 0; i < 5; i++) await Promise.resolve();
    });
    expect(screen.getAllByTestId("composer-picture")).toHaveLength(1);
    await expand();
    await edit("with a picture");
    await press("large-editor-done");
    expect(screen.getAllByTestId("composer-picture")).toHaveLength(1);
    expect(prompt()).toBe("with a picture");
  });

  it("is off while the composer cannot send", async () => {
    await open(false);
    await press("composer-menu");
    expect(screen.getByTestId("composer-menu-expand")).toBeDisabled();
  });

  it("speaks Polish", async () => {
    await open();
    await act(async () => localeStore.getState().setLocale("pl"));
    await expand();
    expect(screen.getByText("Gotowe")).toBeTruthy();
    expect(screen.getByText("Anuluj")).toBeTruthy();
  });
});
