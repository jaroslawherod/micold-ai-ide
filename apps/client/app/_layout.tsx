import React, { useEffect, useMemo } from "react";
import { Slot } from "expo-router";
import { PaperProvider } from "react-native-paper";
import { ApiProvider } from "../src/api/ApiProvider";
import { SessionProvider } from "../src/auth/SessionProvider";
import { paperSettings } from "../src/components/AppIcon";
import { ConnectionBanner } from "../src/components/ConnectionBanner";
import { IntlProvider } from "../src/i18n/IntlProvider";
import { loadBundledFonts } from "../src/platform/fonts";
import { usePreferences } from "../src/platform/preferences";
import { buildTheme } from "../src/theme/buildTheme";
import { useColorScheme } from "../src/theme/useColorScheme";

export default function RootLayout() {
  // The theme preference (2174 FR-016); System follows the operating system's scheme live.
  const system = useColorScheme();
  const chosen = usePreferences((s) => s.theme);
  const scheme = chosen === "system" ? system : chosen;
  const theme = useMemo(() => buildTheme(scheme), [scheme]);
  useEffect(() => {
    void loadBundledFonts();
  }, []);
  return (
    <PaperProvider theme={theme} settings={paperSettings}>
      <IntlProvider>
        <ApiProvider>
          <SessionProvider>
            <ConnectionBanner />
            <Slot />
          </SessionProvider>
        </ApiProvider>
      </IntlProvider>
    </PaperProvider>
  );
}
