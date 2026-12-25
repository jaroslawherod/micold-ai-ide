// The quick switcher (#2061 US4 scenario 2, FR-040): type part of a session, worktree or project
// name, move with the arrow keys, Enter opens the picked session. Ctrl+K / Cmd+K opens it on web
// (shortcuts.ts).
import React, { useEffect, useMemo, useState } from "react";
import { View } from "react-native";
import { AppDialog } from "../../../ui/AppDialog";
import { AppListRow } from "../../../ui/AppListRow";
import { AppText } from "../../../ui/AppText";
import { AppTextField } from "../../../ui/AppTextField";
import type { SessionId } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { sessionLabel } from "../../sessions/label";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { locationTitle } from "../../workspaces/worktreeLabel";
import { filterEntries, switcherEntries } from "./matches";

/** Rows shown at once; the window follows the pick, so every match is reachable by keyboard. */
const VISIBLE = 8;

export interface QuickSwitcherProps {
  visible: boolean;
  onDismiss(): void;
  onOpen(session: SessionId): void;
}

export function QuickSwitcher({ visible, onDismiss, onOpen }: QuickSwitcherProps) {
  const t = useT();
  const snapshot = useSnapshot((s) => s.snapshot);
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState(0);
  const entries = useMemo(() => (snapshot ? switcherEntries(snapshot, (s) => sessionLabel(s, t), (l) => locationTitle(l, t)) : []), [snapshot, t]);
  const shown = useMemo(() => filterEntries(entries, query), [entries, query]);
  useEffect(() => {
    if (visible) {
      setQuery("");
      setPicked(0);
    }
  }, [visible]);
  const pick = Math.max(0, Math.min(picked, shown.length - 1));
  const first = Math.max(0, pick - VISIBLE + 1);
  const open = (index: number) => {
    const entry = shown[index];
    if (!entry) return;
    onDismiss();
    onOpen(entry.session.id);
  };
  const onKeyPress = (e: { nativeEvent: { key: string }; preventDefault?: () => void }) => {
    const key = e.nativeEvent.key;
    // The arrows move the pick, not the caret in the field.
    if (key === "ArrowDown" || key === "ArrowUp") e.preventDefault?.();
    if (key === "ArrowDown") setPicked(Math.max(0, Math.min(pick + 1, shown.length - 1)));
    else if (key === "ArrowUp") setPicked(Math.max(pick - 1, 0));
  };
  return (
    <AppDialog visible={visible} onDismiss={onDismiss} testID="quick-switcher" title={t("switcher.title")} style={{ maxWidth: 640 }}>
      <View style={{ paddingBottom: spacing.lg, gap: spacing.sm }}>
        <AppTextField
          testID="quick-switcher-field"
          label={t("switcher.field")}
          value={query}
          onChangeText={(text) => {
            setQuery(text);
            setPicked(0);
          }}
          onKeyPress={onKeyPress}
          onSubmitEditing={() => open(pick)}
          autoFocus
        />
        <View accessibilityRole="list">
          {shown.length === 0 ? (
            <AppText testID="quick-switcher-empty">{t("switcher.none")}</AppText>
          ) : (
            shown.slice(first, first + VISIBLE).map((entry, j) => {
              const i = first + j;
              return <AppListRow key={entry.session.id} testID={`quick-switcher-row-${i}`} title={entry.label} onPress={() => open(i)} selected={i === pick} truncate="middle" />;
            })
          )}
        </View>
        {shown.length > VISIBLE ? (
          <AppText testID="quick-switcher-count" role="caption" tone="muted">
            {t("switcher.count", { shown: VISIBLE, total: shown.length })}
          </AppText>
        ) : null}
      </View>
    </AppDialog>
  );
}
