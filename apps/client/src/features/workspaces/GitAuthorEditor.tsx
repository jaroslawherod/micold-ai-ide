// A project's git author (#2261, FR-002, FR-003, FR-007): the name and email its sessions commit as.
// Validation here is a convenience (`gitAuthor.ts`); the orchestrator stays authoritative.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { type GitAuthor, validateGitAuthor } from "./gitAuthor";

type Props = {
  /** What the project is called, for the labels. */
  project: string;
  author: GitAuthor | null;
  busy: boolean;
  /** False inside a card whose title already names the group. */
  headed?: boolean;
  /** Saves the author (`null` clears it); `after` runs once it is saved. */
  onSave: (author: GitAuthor | null, after: () => void) => void;
};

export function GitAuthorEditor({ project, author, busy, onSave, headed = true }: Props) {
  const t = useT();
  const [name, setName] = useState(author?.name ?? "");
  const [email, setEmail] = useState(author?.email ?? "");
  const [error, setError] = useState<{ field: "name" | "email"; message: MessageId } | null>(null);
  // Re-seeded from the saved value, not by remounting: a save that fails keeps the typed text.
  useEffect(() => {
    setName(author?.name ?? "");
    setEmail(author?.email ?? "");
    setError(null);
  }, [author?.name, author?.email]);
  const save = () => {
    const check = validateGitAuthor(name, email);
    if (!check.ok) return setError({ field: check.field, message: check.message });
    setError(null);
    // Even when the stored value is unchanged the effect does not fire: reset to the trimmed text.
    onSave(check.author, () => {
      setName(check.author?.name ?? "");
      setEmail(check.author?.email ?? "");
    });
  };
  const field = (which: "name" | "email", value: string, set: (v: string) => void) => (
    <>
      <TextInput
        dense
        label={t(`settings.orchestratorProjects.git.${which}`, { project })}
        accessibilityLabel={t(`settings.orchestratorProjects.git.${which}`, { project })}
        value={value}
        onChangeText={set}
        autoCapitalize="none"
        autoCorrect={false}
        disabled={busy}
      />
      {error?.field === which ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t(error.message)}
        </Text>
      ) : null}
    </>
  );
  return (
    <View testID={`git-author-${project}`} style={{ gap: spacing.xs }}>
      {headed ? <Text variant="labelMedium">{t("settings.orchestratorProjects.git.title")}</Text> : null}
      <Text variant="bodySmall">{t("settings.orchestratorProjects.git.hint")}</Text>
      {field("name", name, setName)}
      {field("email", email, setEmail)}
      <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: spacing.sm }}>
        <Button
          compact
          disabled={busy || author === null}
          onPress={() => onSave(null, () => setError(null))}
          accessibilityLabel={t("settings.orchestratorProjects.git.clear", { project })}
        >
          {t("settings.orchestratorProjects.git.clear", { project })}
        </Button>
        <Button compact disabled={busy} onPress={save} accessibilityLabel={t("settings.orchestratorProjects.git.save", { project })}>
          {t("settings.orchestratorProjects.git.save", { project })}
        </Button>
      </View>
    </View>
  );
}
