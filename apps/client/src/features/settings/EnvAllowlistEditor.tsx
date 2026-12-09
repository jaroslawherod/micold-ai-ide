// A project's environment allowlist (#2175, US13, FR-044, FR-045): the names of the daemon's
// variables its sessions and setup scripts also get. Names only; the orchestrator trims, checks and
// refuses a reserved name, and the client shows that refusal in its own words, with no copy of the
// rule here (plan D23).
import React, { useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";

type Props = {
  /** What the project (or, for the daemon-wide default, the daemon) is called, for the labels. */
  project: string;
  /** The heading and the hint; the project's by default. */
  title?: MessageId;
  hint?: MessageId;
  names: readonly string[];
  busy: boolean;
  /** False inside a card whose title already names the group. */
  headed?: boolean;
  /** Saves the whole list; resolves when it is saved, so the field is cleared only then. */
  onSave: (names: string[], after: () => void) => void;
};

export function EnvAllowlistEditor({ project, title = "settings.orchestratorProjects.env.title", hint = "settings.orchestratorProjects.env.hint", names, busy, onSave, headed = true }: Props) {
  const t = useT();
  const [name, setName] = useState("");
  const entry = name.trim();
  return (
    <View testID={`env-allowlist-${project}`} style={{ gap: spacing.xs }}>
      {headed ? <Text variant="labelMedium">{t(title)}</Text> : null}
      <Text variant="bodySmall">{t(hint)}</Text>
      {names.length === 0 ? <Text variant="bodySmall">{t("settings.orchestratorProjects.none")}</Text> : null}
      {names.map((n) => (
        <View key={n} style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          <Text variant="bodySmall" style={{ flex: 1 }}>
            {n}
          </Text>
          <Button
            compact
            disabled={busy}
            onPress={() =>
              onSave(
                names.filter((x) => x !== n),
                () => undefined,
              )
            }
            accessibilityLabel={t("settings.orchestratorProjects.env.remove", { name: n, project })}
          >
            {t("common.remove")}
          </Button>
        </View>
      ))}
      <TextInput
        dense
        label={t("settings.orchestratorProjects.env.name", { project })}
        accessibilityLabel={t("settings.orchestratorProjects.env.name", { project })}
        value={name}
        onChangeText={setName}
        autoCapitalize="none"
        autoCorrect={false}
        disabled={busy}
      />
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <Button
          compact
          disabled={busy || entry === ""}
          onPress={() => onSave([...names, entry], () => setName(""))}
          accessibilityLabel={t("settings.orchestratorProjects.env.add", { project })}
        >
          {t("settings.orchestratorProjects.env.add", { project })}
        </Button>
      </View>
    </View>
  );
}
