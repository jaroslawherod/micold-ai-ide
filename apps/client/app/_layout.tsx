import React, { useEffect, useMemo, useState } from "react";
import { Slot } from "expo-router";
import { View } from "react-native";
import { PaperProvider } from "react-native-paper";
import { ApiProvider } from "../src/api/ApiProvider";
import { SessionProvider } from "../src/auth/SessionProvider";
import { paperSettings } from "../src/components/AppIcon";
import { ConnectionBanner } from "../src/components/ConnectionBanner";
import { IntlProvider } from "../src/i18n/IntlProvider";
import { isRtl } from "../src/platform/direction";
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
  // Read after mount: the static export renders without a document, and hydration keeps what it rendered.
  const [rtl, setRtl] = useState(false);
  useEffect(() => setRtl(isRtl()), []);
  useEffect(() => {
    void loadBundledFonts();
  }, []);
  return (
    <PaperProvider theme={theme} settings={paperSettings}>
      <IntlProvider>
        <ApiProvider>
          <SessionProvider>
            {/* `dir` gives react-native-web's locale context the page direction, so `start`/`end` styles mirror (2232 FR-008). */}
            <View {...(rtl ? { dir: "rtl" as const } : {})} style={{ flex: 1 }}>
              <ConnectionBanner />
              <Slot />
            </View>
          </SessionProvider>
        </ApiProvider>
      </IntlProvider>
    </PaperProvider>
  );
}
