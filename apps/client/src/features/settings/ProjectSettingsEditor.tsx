// One project's configuration in the orchestrator (#2126 M8, US8, FR-023, FR-026): its repository
// URL, default branch, git author and Jira settings, shown as stored and saved in one patch. The
// orchestrator checks every part (the Jira ones by the daemon's own rules) and refuses the whole
// patch when one is wrong, so the client keeps no copy of the rules; a user without settings-write
// sees the values and is refused `forbidden` on save (FR-004).
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import type { RegistryPatch, RegistryProjectEntry } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";

type Fields = {
  repositoryUrl: string;
  defaultBranch: string;
  authorName: string;
  authorEmail: string;
  jiraSite: string;
  jiraKey: string;
  jiraEmail: string;
  jiraBaseUrl: string;
};

const LABELS: Record<keyof Fields, MessageId> = {
  repositoryUrl: "settings.orchestratorProjects.config.repositoryUrl",
  defaultBranch: "settings.orchestratorProjects.config.defaultBranch",
  authorName: "settings.orchestratorProjects.config.authorName",
  authorEmail: "settings.orchestratorProjects.config.authorEmail",
  jiraSite: "settings.orchestratorProjects.config.jiraSite",
  jiraKey: "settings.orchestratorProjects.config.jiraKey",
  jiraEmail: "settings.orchestratorProjects.config.jiraEmail",
  jiraBaseUrl: "settings.orchestratorProjects.config.jiraBaseUrl",
};

/** The fields as `project` stores them; an unset part is empty. */
export function fieldsOf(project: RegistryProjectEntry): Fields {
  const c = project.jira?.connection;
  return {
    repositoryUrl: project.repositoryUrl ?? "",
    defaultBranch: project.defaultBranch ?? "",
    authorName: project.gitIdentity?.name ?? "",
    authorEmail: project.gitIdentity?.email ?? "",
    jiraSite: c?.site ?? "",
    jiraKey: c?.projectKey ?? "",
    jiraEmail: c?.email ?? "",
    jiraBaseUrl: project.jira?.baseUrl ?? "",
  };
}

const JIRA_FIELDS = ["jiraSite", "jiraKey", "jiraEmail", "jiraBaseUrl"] as const;

/**
 * The patch that stores `f` over `stored`: a blank author or Jira connection is cleared, a blank
 * base URL unset. The Jira settings go only when the user changed them: stored Jira settings make
 * every placement daemon replace its own on the next order, so saving another field must not
 * store them (review A F1).
 */
export function patchOf(f: Fields, stored: Fields): RegistryPatch {
  const v = (s: string) => s.trim();
  const author = v(f.authorName) === "" && v(f.authorEmail) === "" ? null : { name: v(f.authorName), email: v(f.authorEmail) };
  const patch: RegistryPatch = { repositoryUrl: v(f.repositoryUrl), defaultBranch: v(f.defaultBranch), gitIdentity: author };
  if (JIRA_FIELDS.every((key) => v(f[key]) === v(stored[key]))) return patch;
  const connected = [f.jiraSite, f.jiraKey, f.jiraEmail].some((s) => v(s) !== "");
  patch.jira = {
    connection: connected ? { site: v(f.jiraSite), projectKey: v(f.jiraKey), email: v(f.jiraEmail) } : null,
    baseUrl: v(f.jiraBaseUrl) === "" ? null : v(f.jiraBaseUrl),
  };
  return patch;
}

type Props = {
  project: RegistryProjectEntry;
  busy: boolean;
  onSave: (patch: RegistryPatch) => void;
};

export function ProjectSettingsEditor({ project, busy, onSave }: Props) {
  const t = useT();
  const stored = fieldsOf(project);
  const [fields, setFields] = useState(stored);
  const storedKey = JSON.stringify(stored);
  // A save (or another window's) brings new stored values: show them.
  useEffect(() => setFields(JSON.parse(storedKey) as Fields), [storedKey]);
  const changed = JSON.stringify(fields) !== storedKey;
  const input = (key: keyof Fields) => {
    const label = t(LABELS[key], { project: project.name });
    return (
      <TextInput
        key={key}
        dense
        label={label}
        accessibilityLabel={label}
        value={fields[key]}
        onChangeText={(text) => setFields({ ...fields, [key]: text })}
        autoCapitalize="none"
        autoCorrect={false}
        disabled={busy}
      />
    );
  };
  return (
    <View testID={`project-settings-${project.identity}`} style={{ gap: spacing.xs }}>
      <Text variant="labelMedium">{t("settings.orchestratorProjects.config.title")}</Text>
      {input("repositoryUrl")}
      {input("defaultBranch")}
      {input("authorName")}
      {input("authorEmail")}
      <Text variant="labelMedium">{t("settings.jira")}</Text>
      <Text variant="bodySmall">{t("settings.orchestratorProjects.config.jiraHint")}</Text>
      {input("jiraSite")}
      {input("jiraKey")}
      {input("jiraEmail")}
      {input("jiraBaseUrl")}
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <Button
          compact
          disabled={busy || !changed}
          onPress={() => onSave(patchOf(fields, stored))}
          accessibilityLabel={t("settings.orchestratorProjects.config.save", { project: project.name })}
        >
          {t("settings.orchestratorProjects.config.save", { project: project.name })}
        </Button>
      </View>
    </View>
  );
}
