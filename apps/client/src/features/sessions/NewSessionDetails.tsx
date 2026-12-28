// The Details step of the New session dialog (2310 FR-011 to FR-016): the worktree the session goes
// to (project / worktree, branch, daemon, and a Change link back to the Picker), the agent as one
// segmented row, the permission mode of a structured agent as a dropdown showing its hint, and an
// optional first prompt for any agent. It holds no state of its own: the dialog owns the choices and
// the request, so a step change loses nothing.
import React, { type ReactNode } from "react";
import { ScrollView, useWindowDimensions, View } from "react-native";
import type { PermissionMode } from "@micold/protocol";
import { SegmentedChoice } from "./SegmentedChoice";
import { AppButton } from "../../ui/AppButton";
import { AppText } from "../../ui/AppText";
import { AppTextField } from "../../ui/AppTextField";
import { SelectField } from "../../ui/SelectField";
import type { Translator } from "../../i18n/translator";
import { spacing } from "../../theme/tokens.generated";
import { locationTitle } from "../workspaces/worktreeLabel";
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
  message?: ReactNode;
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
  // Room for the title and the buttons around it: the body scrolls on a short viewport, so Start stays on screen.
  const { height } = useWindowDimensions();
  const agents = [...providers.map((p) => ({ value: p, label: p })), { value: TERMINAL, label: t("session.new.terminal") }];
  return (
    <ScrollView testID="new-session-details" style={{ maxHeight: Math.max(120, height - 220), marginHorizontal: -spacing.xs }} contentContainerStyle={{ paddingHorizontal: spacing.xs, gap: spacing.sm }}>
      <View style={{ flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: spacing.sm }}>
        {choice ? (
          <View style={{ flex: 1, minWidth: 0 }}>
            <AppText role="bodyStrong" numberOfLines={1}>
              {t("session.new.header", { project: choice.project.name, name: locationTitle(choice.location, t) })}
            </AppText>
            <AppText role="caption" tone="muted" numberOfLines={1}>
              {choice.location.branch} · {daemonName}
            </AppText>
          </View>
        ) : (
          <View style={{ flex: 1 }} />
        )}
        {canChange ? (
          <AppButton testID="new-session-change" compact onPress={onChange} disabled={busy} label={t("session.new.change")} />
        ) : null}
      </View>
      {typeof message === "string" ? <AppText>{message}</AppText> : message}
      {choice ? (
        <>
          <AppText role="label">{t("session.new.agent")}</AppText>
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
            <AppTextField
              testID="new-session-first-prompt"
              label={t("session.new.firstPrompt")}
              value={prompt}
              onChangeText={onPrompt}
              helper={t("session.new.firstPromptHint")}
              disabled={busy}
              multiline
              numberOfLines={3}
            />
          ) : null}
        </>
      ) : null}
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {failure}
        </AppText>
      ) : null}
    </ScrollView>
  );
}
