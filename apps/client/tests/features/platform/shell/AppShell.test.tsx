// 2174 T060 (US5 scenarios 1-2, FR-007, FR-014): the top app bar of the home screen holds, in order,
// the navigation icon, the app name, Settings and the account menu, whose Sign out signs out
// and lands on sign-in; the navigation icon hides and shows the sidebar and remembers it.
import React from "react";
import { AccessibilityInfo, StyleSheet } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { buildTheme } from "../../../../src/theme/buildTheme";
import { Text } from "react-native";
import { AppShell, type ShellDrawer } from "../../../../src/features/platform/shell/AppShell";
import Index from "../../../../app/(app)/sessions";
import { LAST_KEY, rememberShown } from "../../../../src/features/coordination/desk/selection";
import { localeStore } from "../../../../src/i18n/localeStore";
import { preferences } from "../../../../src/platform/preferences";
import { back, loadPage, routerCalls } from "../../../support/mockRouter";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: jest.fn() }));
const dims = require("react-native/Libraries/Utilities/useWindowDimensions").default as jest.Mock;
const sized = (width: number) => dims.mockReturnValue({ width, height: 900, scale: 1, fontScale: 1 });

beforeEach(() => {
  sized(1280);
  window.localStorage.clear();
  window.sessionStorage.clear();
  loadPage({}, "/sessions");
  localeStore.getState().setLocale("en");
  preferences.getState().setDrawerCollapsed(false);
  // A pulsing indicator never settles `act`; reduced motion keeps the test to one frame.
  jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
});

async function home(mock = createMockApi()) {
  const rendered = renderWithApi(<Index />, mock);
  await rendered.view;
  await act(async () => {});
  rerenderHome = rendered.rerender;
  return rendered.mock;
}
let rerenderHome: (ui: React.ReactElement) => unknown = () => undefined;

describe("app shell", () => {
  it("holds the navigation icon, the app name, the session filters, Settings and the account menu, in that order", async () => {
    await home();
    const bar = within(screen.getByTestId("top-app-bar"));
    expect(bar.getAllByRole("button").map((b) => b.props.testID)).toEqual(["nav-toggle", ...["all", "needs-you", "errors", "working", "idle"].map((f) => `session-filter-${f}`), "settings-open", "account-menu"]);
    expect(bar.getByRole("link", { name: "Micold home" })).toBeOnTheScreen();
    expect(screen.queryByText(/Go to…/)).toBeNull();
    expect(bar.getByRole("button", { name: "Settings" })).toBeOnTheScreen();
    expect(bar.getByRole("button", { name: "Account" })).toBeOnTheScreen();
  });

  // 3069 FR-012: a phone's bar holds one filter control, which opens all five.
  it("holds one filter control on a phone, which opens all of them", async () => {
    sized(390);
    await home();
    expect(screen.queryByTestId("session-filters")).toBeNull();
    expect(screen.getByTestId("session-filter")).toHaveTextContent(/^All \d+/);
    await act(async () => fireEvent.press(screen.getByTestId("session-filter")));
    for (const f of ["all", "needs-you", "errors", "working", "idle"]) expect(screen.getByTestId(`session-filter-${f}`)).toBeTruthy();
    expect(screen.queryByTestId("settings-open")).toBeNull();
  });

  it("shows no language picker", async () => {
    await home();
    expect(screen.queryByRole("radiogroup")).toBeNull();
  });

  it("opens the Settings page from the Settings icon", async () => {
    await home();
    await act(async () => fireEvent.press(screen.getByTestId("settings-open")));
    expect(routerCalls.push).toHaveBeenCalledWith("/settings");
  });

  // #2989: the home link goes to the desk, on the coordinator this window showed last.
  it("opens this window's desk from the home link on every view of All sessions", async () => {
    rememberShown("c2");
    window.localStorage.setItem(LAST_KEY, "c9"); // another window's pick
    for (const params of [{}, { session: "s1" }, { runs: "d1-p1-l2" }]) {
      loadPage(params as Record<string, string>, "/sessions");
      await home();
      await act(async () => fireEvent.press(screen.getByTestId("home-link")));
      expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/coordinator", params: { id: "c2" } });
      await screen.unmount();
    }
  });

  it.each([
    ["the main address", {}, "/", 0],
    ["a coordinator's address", { id: "c1" }, "/coordinator", 0],
    ["another page", {}, "/settings", 1],
  ])("on %s the home link leaves the desk as it is, or opens it", async (_, params, path, pushes) => {
    loadPage(params as Record<string, string>, path);
    await renderWithApi(
      <AppShell>
        <Text>Page</Text>
      </AppShell>,
    ).view;
    await act(async () => {});
    await act(async () => fireEvent.press(screen.getByTestId("home-link")));
    expect(routerCalls.push).toHaveBeenCalledTimes(pushes);
    if (pushes) expect(routerCalls.push).toHaveBeenCalledWith({ pathname: "/", params: {} });
  });

  describe("a drawer with a footer and a maxWidth (#2989)", () => {
    const drawer = (over: Partial<ShellDrawer> = {}): ShellDrawer => ({
      fab: null, railFab: null, destinations: [], header: null, body: <Text>body</Text>, footer: <Text>foot</Text>, maxWidth: 260,
      modalOpen: false, onModalOpen: () => {}, onModalClose: () => {}, view: "x", ...over,
    });
    const show = async (d: ShellDrawer) => {
      await renderWithApi(<AppShell drawer={d}><Text>Page</Text></AppShell>).view;
      await act(async () => {});
    };

    it("caps the standard drawer, keeps the remembered width and pins the footer", async () => {
      preferences.getState().setDrawerWidth(400);
      await show(drawer());
      expect(StyleSheet.flatten(screen.getByTestId("drawer").props.style)).toMatchObject({ width: 260 });
      expect(preferences.getState().drawerWidth).toBe(400);
      expect(within(screen.getByTestId("drawer")).getByText("foot")).toBeTruthy();
      expect(within(screen.getByTestId("drawer-body")).queryByText("foot")).toBeNull();
      preferences.getState().setDrawerWidth(300);
    });

    it("pins the footer in the phone's modal drawer", async () => {
      sized(390);
      await show(drawer({ modalOpen: true }));
      expect(within(screen.getByTestId("modal-drawer")).getByText("foot")).toBeTruthy();
      expect(within(screen.getByTestId("modal-drawer-body")).queryByText("foot")).toBeNull();
    });
  });

  it("names the home link in Polish (BUG-2231)", async () => {
    localeStore.getState().setLocale("pl");
    await home();
    expect(screen.getByRole("link", { name: "Micold, strona główna" })).toBeOnTheScreen();
  });

  it("signs out from the account menu and lands on sign-in", async () => {
    const mock = await home();
    const signOut = jest.spyOn(mock.api.auth, "signOut");
    await act(async () => fireEvent.press(screen.getByTestId("account-menu")));
    await act(async () => fireEvent.press(screen.getByTestId("sign-out")));
    expect(signOut).toHaveBeenCalledTimes(1);
    expect(routerCalls.replace).toHaveBeenCalledWith("/sign-in");
  });

  it("hides and shows the sidebar from the navigation icon, and remembers it", async () => {
    await home();
    const toggle = () => act(async () => fireEvent.press(screen.getByTestId("nav-toggle")));
    expect(screen.getByTestId("sidebar-pane")).toBeOnTheScreen();
    expect(screen.getByTestId("nav-toggle")).toBeExpanded();
    await toggle();
    expect(screen.queryByTestId("sidebar-pane")).toBeNull();
    expect(screen.getByTestId("nav-toggle")).not.toBeExpanded();
    expect(preferences.getState().drawerCollapsed).toBe(true);
    await toggle();
    expect(screen.getByTestId("sidebar-pane")).toBeOnTheScreen();
    expect(preferences.getState().drawerCollapsed).toBe(false);
  });

  it("starts with the sidebar hidden when it was left hidden", async () => {
    preferences.getState().setDrawerCollapsed(true);
    await home();
    expect(screen.queryByTestId("sidebar-pane")).toBeNull();
  });

  it("is in Polish", async () => {
    localeStore.getState().setLocale("pl");
    await home();
    const bar = within(screen.getByTestId("top-app-bar"));
    expect(bar.getByRole("button", { name: "Ustawienia" })).toBeOnTheScreen();
    expect(bar.getByRole("button", { name: "Konto" })).toBeOnTheScreen();
  });
});

/** The testIDs under `id` in document order, of those in `wanted`. */
function order(wanted: string[]): string[] {
  const seen: string[] = [];
  type Node = { props: { testID?: string }; children: (Node | string)[] };
  const walk = (n: Node) => {
    if (n.props.testID && wanted.includes(n.props.testID) && !seen.includes(n.props.testID)) seen.push(n.props.testID);
    for (const c of n.children) if (typeof c !== "string") walk(c);
  };
  walk(screen.root as unknown as Node);
  return seen;
}

// 2174 T087 (US11 scenarios 1, 7; FR-021, FR-025, FR-038, FR-043): the wide layout's navigation drawer.
describe("navigation drawer", () => {
  it("holds the extended FAB first, then the Overview destination, the sidebar and Add project at its end", async () => {
    await home();
    const drawer = screen.getByTestId("drawer");
    expect(StyleSheet.flatten(drawer.props.style)).toMatchObject({ width: 300, backgroundColor: buildTheme("light").extraColors.surfaceContainerLow, borderEndWidth: StyleSheet.hairlineWidth });
    expect(within(drawer).getByText("New session")).toBeOnTheScreen();
    expect(order(["new-session-fab", "overview-destination", "sidebar", "add-project-action"])).toEqual(["new-session-fab", "overview-destination", "sidebar", "add-project-action"]);
    expect(within(drawer).getByTestId("add-project-action")).toBeOnTheScreen();
  });

  it("runs top app bar, drawer (FAB first), content pane in document order", async () => {
    await home();
    expect(order(["top-app-bar", "new-session-fab", "drawer", "content-pane"])).toEqual(["top-app-bar", "drawer", "new-session-fab", "content-pane"]);
  });

  it("opens New session from the FAB", async () => {
    await home();
    await act(async () => fireEvent.press(screen.getByTestId("new-session-fab")));
    expect(screen.getByTestId("new-session-dialog")).toBeOnTheScreen();
  });

  it("disables the FAB with a reason when no daemon is online", async () => {
    const mock = createMockApi();
    const get = mock.api.orchestrator.getSnapshot.bind(mock.api.orchestrator);
    mock.api.orchestrator.getSnapshot = async () => {
      const snap = await get();
      return { ...snap, daemons: snap.daemons.map((d) => ({ ...d, status: "offline" as const })) };
    };
    await home(mock);
    expect(screen.getByTestId("new-session-fab")).toBeDisabled();
  });
});

// 2174 T081 (US2, FR-005, FR-038): below 600 px, one level at a time and a modal drawer.
describe("phone levels", () => {
  beforeEach(() => sized(390));

  it("shows the Overview as the list level, with the floating FAB and no drawer", async () => {
    await home();
    expect(screen.queryByTestId("drawer")).toBeNull();
    expect(screen.getByTestId("overview-grid")).toBeOnTheScreen();
    expect(StyleSheet.flatten(screen.getByTestId("new-session-fab-slot").props.style).position).toBe("absolute");
  });

  it("shows a tapped session alone with a back arrow and no FAB; the back arrow returns to the list", async () => {
    await home();
    await act(async () => fireEvent.press(screen.getAllByTestId("overview-session")[0]!));
    expect(screen.getByTestId("session-content")).toBeOnTheScreen();
    expect(screen.queryByTestId("overview-grid")).toBeNull();
    expect(screen.queryByTestId("new-session-fab")).toBeNull();
    await act(async () => fireEvent.press(screen.getByTestId("session-back")));
    expect(screen.getByTestId("overview-grid")).toBeOnTheScreen();
    expect(routerCalls.back).toHaveBeenCalledTimes(1);
  });

  it("keeps the open session beside the drawer when the window widens", async () => {
    await home();
    await act(async () => fireEvent.press(screen.getAllByTestId("overview-session")[0]!));
    sized(1280);
    await act(async () => void (await rerenderHome(<Index />)));
    expect(screen.getByTestId("drawer")).toBeOnTheScreen();
    expect(screen.getByTestId("session-content")).toBeOnTheScreen();
  });

  it("opens a modal drawer from the navigation icon holding the Overview destination, the sidebar and Add project", async () => {
    await home();
    await act(async () => fireEvent.press(screen.getByTestId("nav-toggle")));
    const drawer = within(screen.getByTestId("modal-drawer"));
    expect(drawer.getByTestId("overview-destination")).toBeOnTheScreen();
    expect(drawer.getByTestId("sidebar")).toBeOnTheScreen();
    expect(drawer.getByTestId("add-project-action")).toBeOnTheScreen();
    expect(drawer.queryByTestId("new-session-fab")).toBeNull();
    expect(screen.getByTestId("nav-toggle")).toBeExpanded();
  });

  it("closes the modal drawer and navigates when a session is chosen in it", async () => {
    await home();
    await act(async () => fireEvent.press(screen.getByTestId("nav-toggle")));
    await act(async () => fireEvent.press(within(screen.getByTestId("modal-drawer")).getAllByTestId("session-row")[0]!));
    expect(screen.queryByTestId("modal-drawer")).toBeNull();
    expect(screen.getByTestId("session-content")).toBeOnTheScreen();
  });

  it("closes the modal drawer without navigating on Back", async () => {
    await home();
    await act(async () => fireEvent.press(screen.getByTestId("nav-toggle")));
    await act(async () => back());
    expect(screen.queryByTestId("modal-drawer")).toBeNull();
    expect(screen.getByTestId("overview-grid")).toBeOnTheScreen();
  });

  it("returns to the list with a notice when the open session ends in another window", async () => {
    const mock = createMockApi();
    await home(mock);
    await act(async () => fireEvent.press(screen.getAllByTestId("overview-session")[0]!));
    const snap = await mock.api.orchestrator.getSnapshot();
    const id = snap.sessions.find((s) => routerCalls.push.mock.calls.at(-1)?.[0]?.params?.session === s.id)!;
    const location = snap.locations.find((l) => l.id === id.locationId)!;
    const project = snap.projects.find((p) => p.id === location.projectId)!;
    await act(async () => mock.api.orchestrator.endSession({ daemon: project.daemonId, session: id.id }));
    await act(async () => {});
    expect(screen.getByTestId("overview-grid")).toBeOnTheScreen();
    expect(screen.getByText("The session you had open has ended.")).toBeOnTheScreen();
  });
});

