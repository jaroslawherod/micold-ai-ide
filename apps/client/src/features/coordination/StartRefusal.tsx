// Why the last start of a task was refused (#2816 FR-018): everything the project lacks for its
// worker, with a link to the project's settings and, for a Git author, to the daemon's part of the guide.
import React from "react";
import { View } from "react-native";
import type { AccessRefusal, MissingItem } from "@micold/protocol";
import { AppText } from "../../ui/AppText";
import { Mark } from "./Mark";
import { DocsLink } from "../../ui/DocsLink";
import { TextLink } from "../../ui/TextLink";
import { useT } from "../../i18n/IntlProvider";
import { DAEMON_AUTHOR_DOCS_URL } from "../../platform/docs";
import { spacing } from "../../theme/tokens.generated";
import { openProjectSettings, PROJECT_SETTINGS_HREF } from "../workspaces/openProjectSettings";
import { TOKEN_REASON_KEY } from "./board";

export function StartRefusal({ task, refusal }: { task: string; refusal: AccessRefusal }) {
  const t = useT();
  const text = (item: MissingItem) =>
    item.item === "author" ? t("board.refusal.author") : t(TOKEN_REASON_KEY[item.reason], { repository: item.repository, names: (item.names ?? []).join(", ") });
  return (
    <View testID={`task-refusal-${task}`} style={{ gap: spacing.xs }}>
      <Mark icon="alert-circle-outline" tone="danger" text={t("board.refusal.title")} />
      {refusal.missing.map((item) => (
        <AppText key={item.item === "author" ? "author" : item.repository} role="caption">
          {text(item)}
        </AppText>
      ))}
      <TextLink label={t("board.refusal.settings")} href={PROJECT_SETTINGS_HREF} testID={`task-refusal-settings-${task}`} onPress={openProjectSettings} />
      {refusal.missing.some((item) => item.item === "author") ? (
        <DocsLink url={DAEMON_AUTHOR_DOCS_URL} label={t("board.refusal.authorDocs")} testID={`task-refusal-author-docs-${task}`} />
      ) : null}
    </View>
  );
}
