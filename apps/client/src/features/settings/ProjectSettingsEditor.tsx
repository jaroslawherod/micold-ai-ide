// One project's configuration in the orchestrator (#2126 M8, US8, FR-023, FR-026): its repository
// URL, default branch and Jira settings, shown as stored and saved in one patch. Its git author has
// its own editor (`GitAuthorEditor`, #2261). The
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
  jiraSite: string;
  jiraKey: string;
  jiraEmail: string;
  jiraBaseUrl: string;
};

const LABELS: Record<keyof Fields, MessageId> = {
  repositoryUrl: "settings.orchestratorProjects.config.repositoryUrl",
  defaultBranch: "settings.orchestratorProjects.config.defaultBranch",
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
    jiraSite: c?.site ?? "",
    jiraKey: c?.projectKey ?? "",
    jiraEmail: c?.email ?? "",
    jiraBaseUrl: project.jira?.baseUrl ?? "",
  };
}

const JIRA_FIELDS = ["jiraSite", "jiraKey", "jiraEmail", "jiraBaseUrl"] as const;

/**
 * The patch that stores `f` over `stored`: a blank Jira connection is cleared, a blank base URL
 * unset; the git author is left as it is. The Jira settings go only when the user changed them: stored Jira settings make
 * every placement daemon replace its own on the next order, so saving another field must not
 * store them (review A F1).
 */
export function patchOf(f: Fields, stored: Fields): RegistryPatch {
  const v = (s: string) => s.trim();
  const patch: RegistryPatch = { repositoryUrl: v(f.repositoryUrl), defaultBranch: v(f.defaultBranch) };
  if (JIRA_FIELDS.every((key) => v(f[key]) === v(stored[key]))) return patch;
  const connected = [f.jiraSite, f.jiraKey, f.jiraEmail].some((s) => v(s) !== "");
  patch.jira = {
    connection: connected ? { site: v(f.jiraSite), projectKey: v(f.jiraKey), email: v(f.jiraEmail) } : null,
    baseUrl: v(f.jiraBaseUrl) === "" ? null : v(f.jiraBaseUrl),
  };
  return patch;
}

/** The fields a part of the editor shows and saves (#2277 FR-013: repository and Jira are groups of their own). */
export type EditorPart = "all" | "repository" | "jira";

const REPOSITORY_FIELDS = ["repositoryUrl", "defaultBranch"] as const;

/** `patchOf` limited to `part`: the repository group never stores Jira settings, the Jira group never the repository. */
export function partPatchOf(part: EditorPart, f: Fields, stored: Fields): RegistryPatch {
  const patch = patchOf(f, stored);
  if (part === "repository") return { repositoryUrl: patch.repositoryUrl, defaultBranch: patch.defaultBranch };
  if (part === "jira") return patch.jira === undefined ? {} : { jira: patch.jira };
  return patch;
}

type Props = {
  project: RegistryProjectEntry;
  busy: boolean;
  onSave: (patch: RegistryPatch) => void;
  part?: EditorPart;
  /** False inside a card whose title already names the group. */
  headed?: boolean;
};

export function ProjectSettingsEditor({ project, busy, onSave, part = "all", headed = true }: Props) {
  const t = useT();
  const stored = fieldsOf(project);
  const [fields, setFields] = useState(stored);
  const keys: readonly (keyof Fields)[] = part === "repository" ? REPOSITORY_FIELDS : part === "jira" ? JIRA_FIELDS : [...REPOSITORY_FIELDS, ...JIRA_FIELDS];
  // Only this part's stored values: a save of another group must not reset this one's edits (FR-014).
  const storedKey = JSON.stringify(keys.map((key) => stored[key]));
  // A save (or another window's) brings new stored values: show them.
  useEffect(() => setFields(fieldsOf(project)), [storedKey]);
  const changed = keys.some((key) => fields[key] !== stored[key]);
  const save: MessageId = part === "repository" ? "settings.project.repository.save" : part === "jira" ? "settings.project.jira.save" : "settings.orchestratorProjects.config.save";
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
    <View testID={part === "all" ? `project-settings-${project.identity}` : `project-settings-${part}-${project.identity}`} style={{ gap: spacing.xs }}>
      {headed && part === "all" ? <Text variant="labelMedium">{t("settings.orchestratorProjects.config.title")}</Text> : null}
      {part !== "jira" ? (
        <>
          {input("repositoryUrl")}
          {input("defaultBranch")}
        </>
      ) : null}
      {part !== "repository" ? (
        <>
          {headed ? <Text variant="labelMedium">{t("settings.jira")}</Text> : null}
          <Text variant="bodySmall">{t("settings.orchestratorProjects.config.jiraHint")}</Text>
          {input("jiraSite")}
          {input("jiraKey")}
          {input("jiraEmail")}
          {input("jiraBaseUrl")}
        </>
      ) : null}
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <Button
          compact
          disabled={busy || !changed}
          onPress={() => onSave(partPatchOf(part, fields, stored))}
          accessibilityLabel={t(save, { project: project.name })}
        >
          {t(save, { project: project.name })}
        </Button>
      </View>
    </View>
  );
}
