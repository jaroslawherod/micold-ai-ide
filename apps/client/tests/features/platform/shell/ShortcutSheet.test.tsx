// 2174 T113 (FR-031, SC-010, contracts/client-ui.md ShortcutSheet): an AppDialog listing every shortcut
// in the registry with its keys; Escape closes it.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ShortcutSheet } from "../../../../src/features/platform/shell/ShortcutSheet";
import { SHORTCUTS, shortcutKeys } from "../../../../src/platform/shortcuts";
import en from "../../../../src/i18n/en.json";
import { pressEscape } from "../../../support/escape";
import { renderWithApi } from "../../../support/renderWithApi";

async function show() {
  const onDismiss = jest.fn();
  const { view } = renderWithApi(<ShortcutSheet visible onDismiss={onDismiss} />);
  await view;
  return onDismiss;
}

describe("ShortcutSheet", () => {
  it("lists every registered shortcut with its action and keys", async () => {
    await show();
    const sheet = screen.getByTestId("shortcut-sheet");
    for (const s of SHORTCUTS) {
      const row = within(sheet).getByTestId(`shortcut-row-${s.id}`);
      expect(row).toHaveTextContent(en[s.label], { exact: false });
      expect(row).toHaveTextContent(shortcutKeys(s.id), { exact: false });
    }
  });

  it("Escape closes it", async () => {
    const onDismiss = await show();
    expect(await pressEscape()).toBe(true);
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });

  it("its Close button closes it", async () => {
    const onDismiss = await show();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Close" })));
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });
});
