// Why the last start of a task was refused (#2816 FR-018): everything the project lacks for its
// worker, with a link to the project's settings and, for a Git author, to the daemon's part of the guide.
import React from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { AccessRefusal, MissingItem } from "@micold/protocol";
import { AppIcon } from "../../components/AppIcon";
import { DocsLink } from "../../components/DocsLink";
import { TextLink } from "../../components/TextLink";
import { useT } from "../../i18n/IntlProvider";
import { DAEMON_AUTHOR_DOCS_URL } from "../../platform/docs";
import { spacing } from "../../theme/tokens.generated";
import { openProjectSettings, PROJECT_SETTINGS_HREF } from "../settings/openProjectSettings";
import { TOKEN_REASON_KEY } from "./board";

export function StartRefusal({ task, refusal }: { task: string; refusal: AccessRefusal }) {
  const t = useT();
  const theme = useTheme();
  const text = (item: MissingItem) =>
    item.item === "author" ? t("board.refusal.author") : t(TOKEN_REASON_KEY[item.reason], { repository: item.repository, names: (item.names ?? []).join(", ") });
  return (
    <View testID={`task-refusal-${task}`} style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
        <AppIcon name="alert-circle-outline" size={16} color={theme.colors.error} />
        <Text variant="bodySmall" style={{ flexShrink: 1, color: theme.colors.error }}>
          {t("board.refusal.title")}
        </Text>
      </View>
      {refusal.missing.map((item) => (
        <Text key={item.item === "author" ? "author" : item.repository} variant="bodySmall">
          {text(item)}
        </Text>
      ))}
      <TextLink label={t("board.refusal.settings")} href={PROJECT_SETTINGS_HREF} testID={`task-refusal-settings-${task}`} onPress={openProjectSettings} />
      {refusal.missing.some((item) => item.item === "author") ? (
        <DocsLink url={DAEMON_AUTHOR_DOCS_URL} label={t("board.refusal.authorDocs")} testID={`task-refusal-author-docs-${task}`} />
      ) : null}
    </View>
  );
}
