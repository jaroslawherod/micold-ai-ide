// The whole input of a permission request whose preview is cut (#3001 US4): read when the dialog opens,
// shown to its last character, and told apart when the request no longer waits or the read failed. It
// answers nothing: the card under it keeps its note and its answers.
import React, { useCallback, useEffect, useRef, useState } from "react";
import { View } from "react-native";
import { ActivityIndicator, useTheme } from "react-native-paper";
import { ApiError } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { useReturnFocus } from "../../../platform/returnFocus";
import { spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppButton, AppDialog, AppText, AppTextField } from "../../../ui";

type Load = { state: "loading" } | { state: "shown"; text: string } | { state: "closed" } | { state: "failed" };

const ICON_SIZE = 16;
/** The text's height: a cut input is long, and the dialog with its title and button stays in a phone's view. */
const TEXT_HEIGHT = 360;

export interface FullInputDialogProps {
  tool: string;
  read(): Promise<string>;
  /** False while nothing can be read: disconnected. */
  enabled: boolean;
  onClose(): void;
}

export function FullInputDialog({ tool, read, enabled, onClose }: FullInputDialogProps) {
  const t = useT();
  const { colors } = useTheme();
  useReturnFocus();
  const [load, setLoad] = useState<Load>({ state: "loading" });
  const reader = useRef(read);
  reader.current = read;
  const start = useCallback(() => {
    setLoad({ state: "loading" });
    reader.current().then(
      (text) => setLoad({ state: "shown", text }),
      (err: unknown) => setLoad({ state: err instanceof ApiError && err.code === "refused" && err.reason === "prompt_closed" ? "closed" : "failed" }),
    );
  }, []);
  useEffect(start, [start]);
  return (
    <AppDialog visible onDismiss={onClose} testID="permission-full" title={t("permission.fullTitle", { tool })} actions={<AppButton testID="permission-full-close" label={t("common.close")} onPress={onClose} />}>
      {load.state === "loading" ? (
        <View accessible accessibilityLiveRegion="polite" style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          <ActivityIndicator size={ICON_SIZE} color={colors.onSurfaceVariant} />
          <AppText tone="muted">{t("permission.loading")}</AppText>
        </View>
      ) : load.state === "shown" ? (
        <AppTextField testID="permission-full-input" label={t("permission.fullLabel")} multiline mono readOnly autoFocus height={TEXT_HEIGHT} value={load.text} onChangeText={() => undefined} />
      ) : load.state === "closed" ? (
        <AppBanner tone="info" testID="permission-full-closed" text={t("permission.closed")} />
      ) : (
        <AppBanner tone="error" testID="permission-full-failed" text={t("permission.loadFailed")} action={{ label: t("permission.tryAgain"), testID: "permission-full-retry", disabled: !enabled, onPress: start }} />
      )}
    </AppDialog>
  );
}
