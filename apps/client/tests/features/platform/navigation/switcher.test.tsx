// Quick switcher (#2061 US4 scenario 2, FR-040).
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { buildFixture } from "@micold/protocol/mock";
import { switcherEntries } from "../../../../src/features/platform/navigation/matches";
import { QuickSwitcher } from "../../../../src/features/platform/navigation/QuickSwitcher";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";
import { pressEscape } from "../../../support/escape";

const flush = () => act(async () => {});
const type = async (text: string) => {
  await fireEvent.changeText(screen.getByTestId("quick-switcher-field"), text);
};
const submit = async () => {
  await fireEvent(screen.getByTestId("quick-switcher-field"), "submitEditing");
};

async function renderSwitcher(onOpen = jest.fn(), onDismiss = jest.fn()) {
  const { view } = renderWithApi(
    <SnapshotProvider>
      <QuickSwitcher visible onDismiss={onDismiss} onOpen={onOpen} />
    </SnapshotProvider>,
  );
  await view;
  await flush();
  return { onOpen, onDismiss };
}

describe("QuickSwitcher", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("filters as the user types and Enter opens the first match", async () => {
    const { onOpen, onDismiss } = await renderSwitcher();
    expect(screen.getByTestId("quick-switcher-row-0")).toBeTruthy();
    await type("project-12 feature-3");
    expect(screen.getByTestId("quick-switcher-row-0")).toHaveProp("accessibilityLabel", expect.stringMatching(/ project-12 \/ feature-3 \//));
    await submit();
    expect(onDismiss).toHaveBeenCalled();
    const fixture = buildFixture();
    const opened = fixture.sessions.find((s) => s.id === onOpen.mock.calls[0][0])!;
    const location = fixture.locations.find((l) => l.id === opened.locationId)!;
    expect(location.name).toBe("feature-3");
  });

  it("moves the pick with the arrow keys and opens it", async () => {
    const { onOpen, onDismiss } = await renderSwitcher();
    const field = screen.getByTestId("quick-switcher-field");
    const key = async (k: string) => {
      await fireEvent(field, "keyPress", { nativeEvent: { key: k } });
    };
    await key("ArrowUp");
    await key("ArrowDown");
    await key("ArrowDown");
    await key("ArrowUp");
    expect(screen.getByTestId("quick-switcher-row-1")).toHaveProp("accessibilityState", expect.objectContaining({ selected: true }));
    await submit();
    const second = switcherEntries(buildFixture(), (s) => s.name)[1]!;
    expect(onOpen).toHaveBeenCalledWith(second.session.id);
    // Escape goes through the overlay stack (2174 FR-009), not the field.
    await pressEscape();
    expect(onDismiss).toHaveBeenCalledTimes(2);
  });

  it("says so when nothing matches, and a press opens a row", async () => {
    const { onOpen } = await renderSwitcher();
    await fireEvent.press(screen.getByTestId("quick-switcher-row-2"));
    expect(onOpen).toHaveBeenCalledTimes(1);
    await type("zzz");
    expect(screen.getByTestId("quick-switcher-empty")).toHaveTextContent("No matching session");
    await submit();
    expect(onOpen).toHaveBeenCalledTimes(1);
  });

  it("keeps the picked row in view past the first rows, and says how many match", async () => {
    const { onOpen } = await renderSwitcher();
    expect(screen.getByTestId("quick-switcher-count")).toHaveTextContent(/^8 of \d+ shown/);
    expect(screen.queryByTestId("quick-switcher-row-8")).toBeNull();
    const field = screen.getByTestId("quick-switcher-field");
    const preventDefault = jest.fn();
    for (let i = 0; i < 9; i++) await fireEvent(field, "keyPress", { nativeEvent: { key: "ArrowDown" }, preventDefault });
    expect(preventDefault).toHaveBeenCalledTimes(9);
    expect(screen.getByTestId("quick-switcher-row-9")).toHaveProp("accessibilityState", expect.objectContaining({ selected: true }));
    expect(screen.queryByTestId("quick-switcher-row-0")).toBeNull();
    await submit();
    expect(onOpen).toHaveBeenCalledWith(switcherEntries(buildFixture(), (s) => s.name)[9]!.session.id);
  });

  it("an arrow on an empty list leaves the first match picked once rows come back", async () => {
    const { onOpen } = await renderSwitcher();
    await type("zzz");
    await fireEvent(screen.getByTestId("quick-switcher-field"), "keyPress", { nativeEvent: { key: "ArrowDown" } });
    await type("");
    await submit();
    expect(onOpen).toHaveBeenCalledWith(switcherEntries(buildFixture(), (s) => s.name)[0]!.session.id);
  });

  it("is translated in Polish", async () => {
    await renderSwitcher();
    await act(async () => localeStore.getState().setLocale("pl"));
    expect(screen.getByText("Przejdź do sesji")).toBeTruthy();
  });
});

