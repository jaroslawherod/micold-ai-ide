// The Picker step of the New session dialog (2310 FR-005 to FR-010): a search box over a scrolling list of
// the worktrees a session can go to, the Recent one first, then one group per project showing its daemon,
// each row with the worktree, its branch, its session count and status. Down and Up move the selection,
// Enter in the search box is Next, "+ New worktree…" starts the new-worktree flow. The dialog owns the pick
// and the Next button; the list logic is `pickerModel`.
import React, { useMemo, useState } from "react";
import { ScrollView, View } from "react-native";
import { Button, Dialog, Searchbar, Text, useTheme } from "react-native-paper";
import type { Daemon, LocationId } from "@micold/protocol";
import { PickerRow } from "../../components/PickerRow";
import type { Translator } from "../../i18n/translator";
import { spacing } from "../../theme/tokens.generated";
import { locationTitle } from "../sidebar/worktreeLabel";
import { moveSelection, pickerModel, type PickerEntry, type WorktreeChoice } from "./worktreeChoices";

export interface NewSessionPickerProps {
  /** The dialog's translator: this renders in a portal, outside the IntlProvider's context. */
  t: Translator["t"];
  /** Every worktree, live or not: the selected one that went offline stays as a pinned row. */
  choices: readonly WorktreeChoice[];
  daemons: readonly Pick<Daemon, "id" | "name">[];
  /** The checked worktree, which may be gone. */
  picked: LocationId | undefined;
  /** The selected worktree and the open session's: the candidates for Recent. */
  preferred?: LocationId;
  open?: LocationId;
  /** Why nothing can be picked, translated (no daemon online, a new worktree not in yet). */
  message?: string;
  onPick(id: LocationId): void;
  /** Enter in the search box. */
  onSubmit(): void;
  /** Absent: no "+ New worktree…" link. */
  onNewWorktree?: () => void;
  /** The name of the project the link is for, shown in its label. */
  newWorktreeProject?: string;
}

type KeyEvent = { nativeEvent: { key: string }; preventDefault?: () => void };

function Heading({ children, hint }: { children: string; hint?: string }) {
  const theme = useTheme();
  return (
    <View accessibilityRole="header" style={{ flexDirection: "row", alignItems: "baseline", gap: spacing.sm, paddingTop: spacing.sm, paddingHorizontal: spacing.md }}>
      <Text variant="labelLarge">{children}</Text>
      {hint !== undefined ? (
        <Text variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant }}>
          {hint}
        </Text>
      ) : null}
    </View>
  );
}

export function NewSessionPicker({ t, choices, daemons, picked, preferred, open, message, onPick, onSubmit, onNewWorktree, newWorktreeProject }: NewSessionPickerProps) {
  const [query, setQuery] = useState("");
  const model = useMemo(() => pickerModel({ choices, daemons, picked, preferred, open, query, t }), [choices, daemons, picked, preferred, open, query, t]);
  // `recent`: the row is not under its project's heading, so it names its project itself.
  const row = (entry: PickerEntry, recent = false) => {
    if (entry.kind === "pinned") {
      const { location, project, sessions = 0 } = entry;
      const title = location ? locationTitle(location, t) : t("session.new.unavailable");
      const status = location ? t("session.new.unavailable") : undefined;
      const label = location && project ? t("session.new.pickerRow", { name: title, project: project.name, branch: location.branch, sessions: t("session.count", { count: sessions }), withStatus: "yes", status }) : title;
      return <PickerRow key={entry.locationId} title={title} branch={location?.branch} project={recent ? project?.name : undefined} count={location ? t("session.count", { count: sessions }) : undefined} status={status} problem selected selectable={false} label={label} onPress={() => undefined} />;
    }
    const { location, project, sessions } = entry.choice;
    const title = locationTitle(location, t);
    const count = t("session.count", { count: sessions });
    const status = location.status ? t(`worktree.status.${location.status}`) : undefined;
    const label = t("session.new.pickerRow", { name: title, project: project.name, branch: location.branch, sessions: count, withStatus: status ? "yes" : "no", status });
    return <PickerRow key={location.id} title={title} branch={location.branch} project={recent ? project.name : undefined} count={count} status={status} problem={!entry.choice.usable} selected={location.id === model.selected} selectable={entry.selectable} label={label} testID={`new-session-row-${location.id}`} onPress={() => onPick(location.id)} />;
  };
  const onKeyPress = (e: KeyEvent) => {
    const delta = e.nativeEvent.key === "ArrowDown" ? 1 : e.nativeEvent.key === "ArrowUp" ? -1 : undefined;
    if (!delta) return;
    e.preventDefault?.();
    const to = moveSelection(model, delta);
    if (to) onPick(to);
  };
  const note = message ?? (model.empty === "no-usable" ? t(onNewWorktree ? "session.new.noUsable" : "session.new.noUsableNoCreate") : undefined);
  const newWorktreeLabel = t("session.new.newWorktree", { project: newWorktreeProject ?? "" });
  return (
    <>
      <Dialog.Content>
        {note ? <Text variant="bodyMedium">{note}</Text> : null}
        {model.empty !== "none" ? (
          <Searchbar
            testID="new-session-location-search"
            placeholder={t("session.new.search")}
            accessibilityLabel={t("session.new.search")}
            value={query}
            onChangeText={setQuery}
            onSubmitEditing={onSubmit}
            onKeyPress={onKeyPress}
            style={{ marginVertical: spacing.xs }}
          />
        ) : null}
        {model.empty === "no-match" ? <Text variant="bodyMedium">{t("session.new.noMatch")}</Text> : null}
      </Dialog.Content>
      <Dialog.ScrollArea style={{ maxHeight: 320 }}>
        <ScrollView>
          <View role="radiogroup" accessibilityRole="radiogroup" testID="new-session-picker">
            {model.recent ? (
              <>
                <Heading>{t("session.new.recent")}</Heading>
                {row(model.recent, true)}
              </>
            ) : null}
            {model.groups.map((g) => (
              <View key={g.project.id}>
                <Heading hint={g.daemonName}>{g.project.name}</Heading>
                {g.rows.map((e) => row(e))}
              </View>
            ))}
          </View>
        </ScrollView>
      </Dialog.ScrollArea>
      {onNewWorktree ? (
        <View style={{ paddingHorizontal: spacing.md, paddingTop: spacing.xs }}>
          <Button testID="new-session-new-worktree" mode="text" onPress={onNewWorktree} accessibilityLabel={newWorktreeLabel} style={{ alignSelf: "flex-start" }}>
            {newWorktreeLabel}
          </Button>
        </View>
      ) : null}
    </>
  );
}
