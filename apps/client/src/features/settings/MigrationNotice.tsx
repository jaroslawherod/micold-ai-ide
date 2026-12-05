// #2126 T055 (US4, contracts/migration.md): a daemon's per-daemon token and projects moved into the
// orchestrator's registry arrive as a token named `daemon-<id>` (or a variant of it when that name
// was taken). The person is told once: the notice names the token and the projects mapped to it,
// and its dismissal is kept under `localStorage` key `micold.migrationNoticesSeen` (names only, no
// value). Without storage the dismissal lasts for the page.
import React, { useState } from "react";
import { View } from "react-native";
import { Button, Text } from "react-native-paper";
import type { GithubTokenEntry } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { browserStorage } from "../../i18n/localeStore";
import { spacing } from "../../theme/tokens.generated";

export const MIGRATION_NOTICES_KEY = "micold.migrationNoticesSeen";
const MIGRATED_PREFIX = "daemon-";

function readSeen(): string[] {
  try {
    const parsed: unknown = JSON.parse(browserStorage()?.getItem(MIGRATION_NOTICES_KEY) ?? "[]");
    return Array.isArray(parsed) ? parsed.filter((n): n is string => typeof n === "string") : [];
  } catch {
    return [];
  }
}

function writeSeen(seen: string[]) {
  try {
    browserStorage()?.setItem(MIGRATION_NOTICES_KEY, JSON.stringify(seen));
  } catch {
    // the dismissal lasts for this page only
  }
}

export function MigrationNotice({ tokens }: { tokens: GithubTokenEntry[] }) {
  const t = useT();
  const [seen, setSeen] = useState<string[]>(readSeen);
  const moved = tokens.filter((token) => token.name.startsWith(MIGRATED_PREFIX) && !seen.includes(token.name));
  if (moved.length === 0) return null;
  const dismiss = () => {
    const next = [...seen, ...moved.map((token) => token.name)];
    setSeen(next);
    writeSeen(next);
  };
  return (
    <View accessibilityRole="alert" testID="settings-migration-notice" style={{ gap: spacing.xs }}>
      {moved.map((token) => (
        <Text key={token.id} variant="bodySmall">
          {t("settings.migrationNotice.moved", {
            name: token.name,
            projects: token.mappedProjects.length > 0 ? token.mappedProjects.join(", ") : t("settings.migrationNotice.noProjects"),
          })}
        </Text>
      ))}
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <Button compact onPress={dismiss} accessibilityLabel={t("settings.migrationNotice.dismiss")}>
          {t("settings.migrationNotice.dismiss")}
        </Button>
      </View>
    </View>
  );
}
