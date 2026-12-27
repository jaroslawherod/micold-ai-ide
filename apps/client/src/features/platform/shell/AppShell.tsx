// The app's frame (2174 FR-007, US5, US11): the 48 px top app bar above the page, then, from 600 px,
// the MD3 navigation drawer beside the content pane (FR-021, FR-025), in that DOM order, so Tab runs
// bar, drawer, content (FR-043). The bar holds the navigation icon, the Micold mark and name as one home link, "Go to… Ctrl+K",
// the Settings icon button and the account menu with Sign out. From 600 px the navigation icon shows
// collapses the drawer to the navigation rail and back, remembered as `drawerCollapsed`, and the
// drawer's end edge resizes it, remembered as `drawerWidth` (FR-026); below 600 px it opens the
// drawer's contents in a modal drawer (FR-005). A page without `drawer` (Settings) keeps the icon's
// state alone. The shell holds the page's one shortcut handler and the "?" sheet (FR-031–FR-033).
import React, { useEffect, useRef, useState, type ReactNode } from "react";
import { View } from "react-native";
import { Button, useTheme } from "react-native-paper";
import { usePathname, useRouter } from "expo-router";
import { IconAction } from "../../../ui/IconAction";
import { ModalDrawer } from "./ModalDrawer";
import { NavigationDrawer } from "./NavigationDrawer";
import { NavigationRail, type RailDestination } from "./NavigationRail";
import { OverflowMenu } from "../../../ui/OverflowMenu";
import { ShortcutSheet } from "./ShortcutSheet";
import { TopAppBar } from "./TopAppBar";
import { useMayChange } from "../../../platform/api/useMayChange";
import { useShortcuts } from "../../../platform/shortcuts";
import { useT } from "../../../i18n/IntlProvider";
import { modKeyLabel } from "../../../platform/keyboard";
import { usePreferences } from "../../../platform/preferences";
import { useLayout } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { windowDesk } from "../../coordination/desk/address";
import { useSignOut } from "../../access/signOut";

/** The navigation drawer's contents, and the phone's modal drawer that shows them below 600 px. */
export interface ShellDrawer {
  /** The extended New session FAB: first in the standard drawer, absent from the modal one. */
  fab: ReactNode;
  /** The icon-only New session FAB, first in the rail. */
  railFab: ReactNode;
  /** The rail's destinations (the Overview). */
  destinations: readonly RailDestination[];
  /** The destinations that stay put while the body scrolls (the Overview). */
  header: ReactNode;
  /** The tree and Add project at its end. */
  body: ReactNode;
  /** Stays put at the drawer's end, under the scrolling body. */
  footer?: ReactNode;
  /** The rail's counterpart of `footer`, above its expand control. */
  railFoot?: ReactNode;
  /** Below 600 px: something the closed drawer counts waits for the user; its button carries a mark. */
  waits?: boolean;
  /** The most the standard drawer may take of this page; the remembered width is not changed. */
  maxWidth?: number;
  /** Below 600 px: whether the modal drawer is open, and its controls (a history entry, FR-005). */
  modalOpen: boolean;
  onModalOpen(): void;
  onModalClose(): void;
  /** What the content pane shows: closing the modal drawer over the same view refocuses the navigation icon. */
  view: string;
}

/** The view the modal drawer was open over: the router mounts the page afresh for each history entry,
 * so the closed drawer's page refocuses the navigation icon from here when it shows that view (FR-043). */
let closedOver: string | undefined;

export interface AppShellProps {
  /** Opens the quick switcher (also Ctrl/Cmd+K). */
  onGoTo(): void;
  /** Opens New session on Alt+N (or says why it cannot); absent only where the shortcut does not apply. */
  onNewSession?(): void;
  /** Alt+Down / Alt+Up: the next or previous session. */
  onStep?(by: 1 | -1): void;
  /** Content scrolls under the bar: it takes the surface-container tone. */
  scrolled?: boolean;
  drawer?: ShellDrawer;
  children: ReactNode;
}

export function AppShell({ onGoTo, onNewSession, onStep, scrolled = false, drawer, children }: AppShellProps) {
  const t = useT();
  const theme = useTheme();
  const router = useRouter();
  const pathname = usePathname();
  const signOut = useSignOut();
  const mayChange = useMayChange();
  const { wide } = useLayout();
  const collapsed = usePreferences((s) => s.drawerCollapsed);
  const setCollapsed = usePreferences((s) => s.setDrawerCollapsed);
  const width = usePreferences((s) => s.drawerWidth);
  const setWidth = usePreferences((s) => s.setDrawerWidth);
  const [sheet, setSheet] = useState(false);
  useShortcuts({
    switcher: onGoTo,
    sheet: () => setSheet(true),
    // A viewer has no New session: Alt+N does nothing (#1736 FR-004).
    newSession: mayChange ? onNewSession : undefined,
    next: onStep && (() => onStep(1)),
    previous: onStep && (() => onStep(-1)),
  });
  // The home link opens the desk on this window's coordinator; on the desk it leaves the screen as it is (BUG-2231, #2989).
  const onDesk = pathname === "/" || pathname === "/coordinator";
  const home = { label: t("shell.home"), onPress: () => (onDesk ? undefined : router.push(windowDesk() as never)) };
  const navIcon = useRef<React.ComponentRef<typeof View>>(null);
  const goTo = t("shell.goTo", { mod: modKeyLabel() });
  const modal = drawer && !wide;
  const modalOpen = !!drawer?.modalOpen;
  const view = drawer?.view;
  useEffect(() => {
    if (modalOpen) {
      return () => {
        closedOver = view;
      };
    }
    if (closedOver !== undefined && closedOver === view) {
      type Focusable = { focus?: () => void; matches?: (s: string) => boolean; querySelector?: (s: string) => Focusable | null };
      const node = navIcon.current as unknown as Focusable | null;
      (node?.matches?.("[tabindex]") ? node : (node?.querySelector?.("[tabindex]") ?? node))?.focus?.();
    }
    closedOver = undefined;
  }, [modalOpen, view]);
  const navigation = modal
    ? { label: t(drawer.waits ? "shell.nav.openWaits" : "shell.nav.open"), mark: drawer.waits ?? false, onPress: drawer.onModalOpen, expanded: drawer.modalOpen, ref: navIcon }
    : { label: t(collapsed ? "shell.nav.show" : "shell.nav.hide"), onPress: () => setCollapsed(!collapsed), expanded: !collapsed, ref: navIcon };
  return (
    <View style={{ flex: 1, backgroundColor: theme.colors.surface }}>
      <TopAppBar title={t("app.title")} home={home} scrolled={scrolled} navigation={navigation}>
        <Button mode="text" compact testID="quick-switcher-open" onPress={onGoTo} accessibilityLabel={goTo}>
          {goTo}
        </Button>
        <IconAction icon="cog-outline" label={t("settings.open")} onPress={() => router.push("/settings" as never)} testID="settings-open" />
        <OverflowMenu
          icon="account-circle-outline"
          label={t("shell.account")}
          testID="account-menu"
          items={[{ id: "sign-out", label: t("shell.signOut"), icon: "logout", onPress: () => void signOut() }]}
        />
      </TopAppBar>
      <View style={{ flex: 1, minHeight: 0, flexDirection: "row" }}>
        {drawer && wide && collapsed ? (
          <NavigationRail label={t("shell.drawer")} expandLabel={t("shell.nav.show")} fab={drawer.railFab} destinations={drawer.destinations} foot={drawer.railFoot} onExpand={() => setCollapsed(false)} />
        ) : null}
        {drawer && wide && !collapsed ? (
          <NavigationDrawer
            width={width}
            maxWidth={drawer.maxWidth}
            footer={drawer.footer}
            onResize={setWidth}
            resizeLabel={t("shell.resize")}
            label={t("shell.drawer")}
            header={
              <>
                {drawer.fab}
                {drawer.header}
              </>
            }
          >
            {drawer.body}
          </NavigationDrawer>
        ) : null}
        <View testID="content-pane" style={{ flex: 1, minWidth: 0, minHeight: 0, backgroundColor: theme.colors.surface }}>
          {children}
        </View>
      </View>
      {modal ? (
        <ModalDrawer open={drawer.modalOpen} onClose={drawer.onModalClose} returnFocusTo={navIcon} label={t("shell.drawer")} footer={drawer.footer}>
          <View style={{ padding: spacing.md, gap: spacing.sm }}>{drawer.header}</View>
          {drawer.body}
        </ModalDrawer>
      ) : null}
      <ShortcutSheet visible={sheet} onDismiss={() => setSheet(false)} />
    </View>
  );
}
