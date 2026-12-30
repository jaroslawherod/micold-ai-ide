// 2174 T108 (FR-026, US7 scenario 3, US11 scenario 1, contracts/client-ui.md NavigationRail): the
// collapsed drawer, at most 80 px wide, holding the icon-only FAB, the destinations and the expand control.
import React from "react";
import { StyleSheet } from "react-native";
import { Text } from "react-native-paper";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { NavigationRail } from "../../../../src/features/platform/shell/NavigationRail";
import { renderWithApi } from "../../../support/renderWithApi";
import { buildTheme } from "../../../../src/theme/buildTheme";
import { shape } from "../../../../src/theme/tokens.generated";

const colors = buildTheme("light").colors;
const flat = (testID: string) => StyleSheet.flatten(screen.getByTestId(testID).props.style as never) as Record<string, unknown>;

async function show() {
  const onExpand = jest.fn();
  const onOverview = jest.fn();
  const { view } = renderWithApi(
    <NavigationRail
      label="Navigation"
      expandLabel="Show navigation"
      fab={<Text testID="fab">fab</Text>}
      destinations={[{ id: "overview", icon: "view-dashboard-outline", label: "Overview", selected: true, onPress: onOverview }]}
      onExpand={onExpand}
    />,
  );
  await view;
  return { onExpand, onOverview };
}

describe("NavigationRail", () => {
  it("is a named navigation landmark at most 80 px wide", async () => {
    await show();
    const rail = screen.getByTestId("rail");
    expect(rail.props.role).toBe("navigation");
    expect(rail.props.accessibilityLabel).toBe("Navigation");
    const style = StyleSheet.flatten(rail.props.style as never) as { width: number };
    expect(style.width).toBeLessThanOrEqual(80);
  });

  it("orders the FAB, the destinations, then the expand control", async () => {
    await show();
    const ids: string[] = [];
    const walk = (n: { props?: { testID?: string }; children?: unknown[] } | string) => {
      if (typeof n === "string") return;
      if (n.props?.testID && ["fab", "rail-destination-overview", "rail-expand"].includes(n.props.testID)) ids.push(n.props.testID);
      for (const c of n.children ?? []) walk(c as never);
    };
    walk(screen.getByTestId("rail") as never);
    expect([...new Set(ids)]).toEqual(["fab", "rail-destination-overview", "rail-expand"]);
  });

  it("a destination is a named button marked current when selected, and opens on press", async () => {
    const { onOverview } = await show();
    const dest = screen.getByRole("button", { name: "Overview" });
    expect(dest.props["aria-current"]).toBe("page");
    await act(async () => fireEvent.press(dest));
    expect(onOverview).toHaveBeenCalledTimes(1);
  });

  it("the expand control calls onExpand", async () => {
    const { onExpand } = await show();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Show navigation" })));
    expect(onExpand).toHaveBeenCalledTimes(1);
  });

  it("shows a destination's badge and names it (#2989)", async () => {
    await renderWithApi(
      <NavigationRail
        label="Navigation"
        expandLabel="Show navigation"
        fab={null}
        destinations={[
          { id: "a", icon: "account-tie-outline", label: "Payments", badge: { count: 2, label: "2 items need you" }, onPress: () => {} },
          { id: "b", icon: "account-tie-outline", label: "Search", onPress: () => {} },
        ]}
        onExpand={() => {}}
      />,
    ).view;
    expect(screen.getByRole("button", { name: "Payments, 2 items need you" })).toBeTruthy();
    expect(screen.getByTestId("rail-badge-a")).toHaveTextContent("2");
    expect(screen.getByRole("button", { name: "Search" })).toBeTruthy();
    expect(screen.queryByTestId("rail-badge-b")).toBeNull();
  });

  it("scrolls its destinations and keeps the expand control outside them", async () => {
    await show();
    const body = within(screen.getByTestId("rail-body"));
    expect(body.getByTestId("rail-destination-overview")).toBeTruthy();
    expect(body.queryByTestId("rail-expand")).toBeNull();
    expect(body.queryByTestId("fab")).toBeNull();
    expect(screen.getByTestId("rail-expand")).toBeTruthy();
  });

  it("keeps what its foot holds outside the scrolled part, before the expand control (#3030)", async () => {
    await renderWithApi(<NavigationRail label="Navigation" expandLabel="Show navigation" fab={null} destinations={[]} onExpand={() => {}} foot={<Text testID="foot">x</Text>} />).view;
    expect(within(screen.getByTestId("rail-body")).queryByTestId("foot")).toBeNull();
    const order = screen.getAllByTestId(/^(foot|rail-expand)$/).map((n) => n.props.testID);
    expect(order).toEqual(["foot", "rail-expand"]);
  });

  it("fills the selected destination's tile, icon and label together, at shape.medium (#3127)", async () => {
    await show();
    expect(flat("rail-destination-overview")).toMatchObject({ backgroundColor: colors.primaryContainer, borderRadius: shape.medium });
  });

  // Hover is the web's: e2e/geometry.spec.ts.
  it("leaves an unselected tile clear (#3127)", async () => {
    await renderWithApi(<NavigationRail label="Navigation" expandLabel="Show navigation" fab={null} destinations={[{ id: "a", icon: "account-tie-outline", label: "Payments", onPress: () => {} }]} onExpand={() => {}} />).view;
    expect(flat("rail-destination-a").backgroundColor).toBe("transparent");
  });

  it("draws a 1 px end edge (#3127)", async () => {
    await show();
    expect(flat("rail").borderEndWidth).toBe(1);
  });
});
