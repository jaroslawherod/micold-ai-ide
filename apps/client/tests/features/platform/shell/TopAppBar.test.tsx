// 2174 T050 (FR-007, FR-036, FR-041, contracts/client-ui.md TopAppBar): navigation icon, title,
// trailing actions; 48 px tall; scrolled-under tone.
import React from "react";
import { StyleSheet, Text } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { TopAppBar } from "../../../../src/features/platform/shell/TopAppBar";
import { buildTheme } from "../../../../src/theme/buildTheme";
import { renderWithApi } from "../../../support/renderWithApi";

const onHome = jest.fn();

async function show(scrolled?: boolean) {
  const onNav = jest.fn();
  onHome.mockClear();
  const { view } = renderWithApi(
    <TopAppBar navigation={{ label: "Hide navigation", onPress: onNav, expanded: true }} title="Micold" home={{ label: "Micold home", onPress: onHome }} scrolled={scrolled}>
      <Text testID="trailing">x</Text>
    </TopAppBar>,
  );
  await view;
  return onNav;
}

const bg = () => StyleSheet.flatten(screen.getByTestId("top-app-bar").props.style).backgroundColor;

describe("TopAppBar", () => {
  it("holds the navigation icon, the home link, then the trailing actions", async () => {
    const onNav = await show();
    const nav = screen.getByTestId("nav-toggle");
    expect(nav.props.accessibilityLabel).toBe("Hide navigation");
    await act(async () => fireEvent.press(nav));
    expect(onNav).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("link", { name: "Micold home" })).toBeTruthy();
    expect(screen.getByTestId("trailing")).toBeTruthy();
  });

  it("presses the mark and name as one link home, 48 px tall", async () => {
    await show();
    const link = screen.getByTestId("home-link");
    expect(link).toHaveTextContent("Micold");
    expect(StyleSheet.flatten(link.props.style).height).toBe(48);
    await act(async () => fireEvent.press(link));
    expect(onHome).toHaveBeenCalledTimes(1);
  });

  it("marks whether the navigation it toggles is expanded", async () => {
    await show();
    expect(screen.getByTestId("nav-toggle")).toBeExpanded();
  });

  it("is 48 px tall", async () => {
    await show();
    expect(StyleSheet.flatten(screen.getByTestId("top-app-bar").props.style).height).toBe(48);
  });

  it("switches to the surface-container tone when content scrolls under it", async () => {
    const theme = buildTheme("light");
    await show(false);
    expect(bg()).toBe(theme.colors.surface);
    await screen.unmount();
    await show(true);
    expect(bg()).toBe(theme.extraColors.surfaceContainer);
  });

  it("carries a mark on the navigation icon only when asked to, hidden from screen readers (#3030)", async () => {
    await show();
    expect(screen.queryByTestId("nav-toggle-mark")).toBeNull();
    await screen.unmount();
    await renderWithApi(<TopAppBar navigation={{ label: "Open navigation, something waits for you", onPress: () => {}, mark: true }} title="Micold" home={{ label: "Micold home", onPress: onHome }} />).view;
    const mark = screen.getByTestId("nav-toggle-mark", { includeHiddenElements: true });
    expect(mark).toHaveTextContent(/^$/);
    expect(screen.queryByTestId("nav-toggle-mark")).toBeNull();
    expect(screen.getByRole("button", { name: "Open navigation, something waits for you" })).toBeTruthy();
  });
});
