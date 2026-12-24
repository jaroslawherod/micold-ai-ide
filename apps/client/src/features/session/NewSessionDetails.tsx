// The Details step of the New session dialog (2310 FR-011 to FR-016): the worktree the session goes
// to (project / worktree, branch, daemon, and a Change link back to the Picker), the agent as one
// segmented row, the permission mode of a structured agent as a dropdown showing its hint, and an
// optional first prompt for any agent. It holds no state of its own: the dialog owns the choices and
// the request, so a step change loses nothing.
import React from "react";
import { ScrollView, useWindowDimensions, View } from "react-native";
import { Button, Text, TextInput, useTheme } from "react-native-paper";
import type { PermissionMode } from "@micold/protocol";
import { SegmentedChoice } from "../../components/SegmentedChoice";
import { SelectField } from "../../components/SelectField";
import type { Translator } from "../../i18n/translator";
import { spacing } from "../../theme/tokens.generated";
import { locationTitle } from "../sidebar/worktreeLabel";
import { PERMISSION_MODES } from "./permissionModes";
import type { WorktreeChoice } from "./worktreeChoices";

export const TERMINAL = "terminal";

export interface NewSessionDetailsProps {
  /** The dialog's translator: this renders in a portal, outside the IntlProvider's context. */
  t: Translator["t"];
  /** The worktree the session goes to; absent when it is gone or not in the feed yet. */
  choice: WorktreeChoice | undefined;
  daemonName: string;
  /** Why there is nothing to start in, translated; absent when `choice` is. */
  message?: string;
  /** Change is offered: there is a list to go back to. */
  canChange: boolean;
  providers: readonly string[];
  kind: string;
  mode: PermissionMode;
  /** The model options of a structured Claude Code session (#1737); absent when the session has no model to pick. */
  models?: readonly { value: string; label: string }[] | undefined;
  model: string;
  offersMode: boolean;
  offersPrompt: boolean;
  prompt: string;
  busy: boolean;
  /** The refusal of the last start, already translated. */
  failure?: string;
  onChange(): void;
  onKind(kind: string): void;
  onMode(mode: PermissionMode): void;
  onModel(model: string): void;
  onPrompt(text: string): void;
}

export function NewSessionDetails({ t, choice, daemonName, message, canChange, providers, kind, mode, models, model, offersMode, offersPrompt, prompt, busy, failure, onChange, onKind, onMode, onModel, onPrompt }: NewSessionDetailsProps) {
  const theme = useTheme();
  // Room for the title and the buttons around it: the body scrolls on a short viewport, so Start stays on screen.
  const { height } = useWindowDimensions();
  const agents = [...providers.map((p) => ({ value: p, label: p })), { value: TERMINAL, label: t("session.new.terminal") }];
  return (
    <ScrollView testID="new-session-details" style={{ maxHeight: Math.max(120, height - 220) }} contentContainerStyle={{ paddingHorizontal: spacing.lg, gap: spacing.sm }}>
      <View style={{ flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: spacing.sm }}>
        {choice ? (
          <View style={{ flex: 1, minWidth: 0 }}>
            <Text variant="titleSmall" numberOfLines={1}>
              {t("session.new.header", { project: choice.project.name, name: locationTitle(choice.location, t) })}
            </Text>
            <Text variant="bodySmall" numberOfLines={1} style={{ color: theme.colors.onSurfaceVariant }}>
              {choice.location.branch} · {daemonName}
            </Text>
          </View>
        ) : (
          <View style={{ flex: 1 }} />
        )}
        {canChange ? (
          <Button testID="new-session-change" mode="text" compact onPress={onChange} disabled={busy} accessibilityLabel={t("session.new.change")}>
            {t("session.new.change")}
          </Button>
        ) : null}
      </View>
      {message ? <Text variant="bodyMedium">{message}</Text> : null}
      {choice ? (
        <>
          <Text variant="labelLarge">{t("session.new.agent")}</Text>
          <SegmentedChoice testID="new-session-agent" label={t("session.new.agent")} value={kind} options={agents} onChange={onKind} disabled={busy} />
          {models ? (
            <View testID="new-session-model">
              <SelectField testID="new-session-model-select" label={t("model.label")} value={model} options={models.some((m) => m.value === model) ? models : [...models, { value: model, label: model }]} onChange={onModel} disabled={busy} />
            </View>
          ) : null}
          {offersMode ? (
            <View testID="new-session-mode">
              <SelectField
                testID="new-session-mode-select"
                label={t("mode.label")}
                value={mode}
                options={PERMISSION_MODES.map((m) => ({ value: m.value, label: t(m.label), hint: t(m.hint) }))}
                onChange={onMode}
                disabled={busy}
              />
            </View>
          ) : null}
          {offersPrompt ? (
            <View>
              <TextInput
                testID="new-session-first-prompt"
                label={t("session.new.firstPrompt")}
                accessibilityLabel={t("session.new.firstPrompt")}
                value={prompt}
                onChangeText={onPrompt}
                disabled={busy}
                multiline
                numberOfLines={3}
              />
              <Text variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant }}>
                {t("session.new.firstPromptHint")}
              </Text>
            </View>
          ) : null}
        </>
      ) : null}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall" style={{ color: theme.colors.error }}>
          {failure}
        </Text>
      ) : null}
    </ScrollView>
  );
}
