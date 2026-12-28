// Why the last start of a task was refused: everything the project lacks for its worker (#2816 FR-018), with a link to
// the project's settings and, for a Git author, to the daemon's part of the guide; and what is wrong with the project's
// flow, or the issue, and where (#3060 FR-013, FR-022, FR-023). What a line quotes from the server stays as it is.
import React, { type ReactNode } from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import type { AccessRefusal, FlowRefusal, FlowUnread, MissingItem } from "@micold/protocol";
import { AppSpan, AppText } from "../../ui";
import { AppIcon } from "../../ui/AppIcon";
import { DocsLink } from "../../ui/DocsLink";
import { TextLink } from "../../ui/TextLink";
import { useT } from "../../i18n/IntlProvider";
import { DAEMON_AUTHOR_DOCS_URL, FLOW_MISTAKES_DOCS_URL, FLOW_START_DOCS_URL } from "../../platform/docs";
import { spacing } from "../../theme/tokens.generated";
import { openProjectSettings, PROJECT_SETTINGS_HREF } from "../workspaces/openProjectSettings";
import { FLOW_UNREAD_KEY, TOKEN_REASON_KEY } from "./board";

/** What failed, over the lines that say why. */
function Refusal({ title, testID, children }: { title: string; testID: string; children: ReactNode }) {
  const theme = useTheme();
  return (
    <View testID={testID} style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
        <AppIcon name="alert-circle-outline" size={16} color={theme.colors.error} />
        <View style={{ flexShrink: 1 }}>
          <AppText role="caption" tone="danger">
            {title}
          </AppText>
        </View>
      </View>
      {children}
    </View>
  );
}

function SettingsLink({ testID }: { testID: string }) {
  const t = useT();
  return <TextLink label={t("board.refusal.settings")} href={PROJECT_SETTINGS_HREF} testID={testID} onPress={openProjectSettings} />;
}

export function StartRefusal({ task, refusal }: { task: string; refusal: AccessRefusal }) {
  const t = useT();
  const text = (item: MissingItem) =>
    item.item === "author" ? t("board.refusal.author") : t(TOKEN_REASON_KEY[item.reason], { repository: item.repository, names: (item.names ?? []).join(", ") });
  return (
    <Refusal title={t("board.refusal.title")} testID={`task-refusal-${task}`}>
      {refusal.missing.map((item) => (
        <AppText key={item.item === "author" ? "author" : item.repository} role="caption">
          {text(item)}
        </AppText>
      ))}
      <SettingsLink testID={`task-refusal-settings-${task}`} />
      {refusal.missing.some((item) => item.item === "author") ? (
        <DocsLink url={DAEMON_AUTHOR_DOCS_URL} label={t("board.refusal.authorDocs")} testID={`task-refusal-author-docs-${task}`} />
      ) : null}
    </Refusal>
  );
}

/** What the project's settings can put right: its token, its repositories and the default branch of its harness. */
const IN_SETTINGS: ReadonlySet<FlowUnread> = new Set(["not_on_github", "refused", "not_found", "labels_unread"]);

export function FlowRefused({ task, refusal }: { task: string; refusal: FlowRefusal }) {
  const t = useT();
  const testID = `task-flow-refusal-${task}`;
  const startDocs = <DocsLink url={FLOW_START_DOCS_URL} label={t("board.flowRefusal.startDocs")} testID={`task-flow-docs-${task}`} />;
  switch (refusal.kind) {
    case "mistakes":
      return (
        <Refusal title={t("board.flowRefusal.title.mistakes")} testID={testID}>
          {refusal.mistakes.map(({ file, line, reason }, at) => (
            <AppText key={at} role="caption" testID={`task-flow-mistake-${task}-${at}`}>
              <AppSpan code>{line == null ? file : `${file}:${line}`}</AppSpan>
              {`: ${reason}`}
            </AppText>
          ))}
          {refusal.more ? (
            <AppText role="caption" tone="muted">
              {t("board.flowRefusal.more", { count: refusal.more })}
            </AppText>
          ) : null}
          <AppText role="caption" tone="muted">
            {t("board.flowRefusal.next.mistakes", { commit: refusal.commit.slice(0, 7) })}
          </AppText>
          <DocsLink url={FLOW_MISTAKES_DOCS_URL} label={t("board.flowRefusal.mistakesDocs")} testID={`task-flow-docs-${task}`} />
        </Refusal>
      );
    case "unreadable":
      return (
        <Refusal title={t("board.flowRefusal.title.unreadable")} testID={testID}>
          <AppText role="caption">{t(FLOW_UNREAD_KEY[refusal.reason])}</AppText>
          <AppText role="caption" tone="muted">
            {refusal.detail}
          </AppText>
          <AppText role="caption" tone="muted">
            {t("board.flowRefusal.next.unreadable")}
          </AppText>
          {IN_SETTINGS.has(refusal.reason) ? <SettingsLink testID={`task-flow-settings-${task}`} /> : null}
          {startDocs}
        </Refusal>
      );
    case "not_ready":
      return (
        <Refusal title={t("board.flowRefusal.title.notReady")} testID={testID}>
          {refusal.missing.map((missing, at) => (
            <AppText key={at} role="caption">
              {missing}
            </AppText>
          ))}
          <AppText role="caption" tone="muted">
            {t("board.flowRefusal.next.notReady")}
          </AppText>
          {startDocs}
        </Refusal>
      );
  }
}
