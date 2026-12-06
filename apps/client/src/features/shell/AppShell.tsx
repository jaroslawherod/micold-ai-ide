// The app's frame (2174 FR-007, US5): the 48 px top app bar above the page. The bar holds the
// navigation icon, the app name, "Go to… Ctrl+K", the Settings icon button and the account menu with
// Sign out. Until M3b and M4b give the navigation icon its drawer and rail, it shows and hides the
// sidebar beside the home screen at every width, remembered as `drawerCollapsed`.
import React, { type ReactNode } from "react";
import { View } from "react-native";
import { Button, useTheme } from "react-native-paper";
import { useRouter } from "expo-router";
import { IconAction } from "../../components/IconAction";
import { OverflowMenu } from "../../components/OverflowMenu";
import { TopAppBar } from "../../components/TopAppBar";
import { useT } from "../../i18n/IntlProvider";
import { modKeyLabel } from "../../platform/keyboard";
import { usePreferences } from "../../platform/preferences";
import { useSignOut } from "./signOut";

export interface AppShellProps {
  /** Opens the quick switcher. */
  onGoTo(): void;
  /** Content scrolls under the bar: it takes the surface-container tone. */
  scrolled?: boolean;
  children: ReactNode;
}

export function AppShell({ onGoTo, scrolled = false, children }: AppShellProps) {
  const t = useT();
  const theme = useTheme();
  const router = useRouter();
  const signOut = useSignOut();
  const collapsed = usePreferences((s) => s.drawerCollapsed);
  const setCollapsed = usePreferences((s) => s.setDrawerCollapsed);
  const goTo = t("shell.goTo", { mod: modKeyLabel() });
  return (
    <View style={{ flex: 1, backgroundColor: theme.colors.background }}>
      <TopAppBar
        title={t("app.title")}
        scrolled={scrolled}
        navigation={{ label: t(collapsed ? "shell.nav.show" : "shell.nav.hide"), onPress: () => setCollapsed(!collapsed), expanded: !collapsed }}
      >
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
      <View style={{ flex: 1, minHeight: 0 }}>{children}</View>
    </View>
  );
}
