// The quick switcher (#2061 US4 scenario 2, FR-040): type part of a session, worktree or project
// name, move with the arrow keys, Enter opens the picked session. Ctrl+K / Cmd+K opens it on web.
import React, { useEffect, useMemo, useState } from "react";
import { Platform, View } from "react-native";
import { Dialog, List, Portal, Text, TextInput, useTheme } from "react-native-paper";
import type { SessionId } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { sessionLabel } from "../session/label";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { filterEntries, switcherEntries } from "./matches";

const MAX_SHOWN = 50;

export interface QuickSwitcherProps {
  visible: boolean;
  onDismiss(): void;
  onOpen(session: SessionId): void;
}

export function QuickSwitcher({ visible, onDismiss, onOpen }: QuickSwitcherProps) {
  const t = useT();
  const theme = useTheme();
  const snapshot = useSnapshot((s) => s.snapshot);
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState(0);
  const entries = useMemo(() => (snapshot ? switcherEntries(snapshot, (s) => sessionLabel(s, t)) : []), [snapshot, t]);
  const shown = useMemo(() => filterEntries(entries, query).slice(0, MAX_SHOWN), [entries, query]);
  useEffect(() => {
    if (visible) {
      setQuery("");
      setPicked(0);
    }
  }, [visible]);
  const pick = Math.min(picked, Math.max(shown.length - 1, 0));
  const open = (index: number) => {
    const entry = shown[index];
    if (!entry) return;
    onDismiss();
    onOpen(entry.session.id);
  };
  const onKeyPress = (key: string) => {
    if (key === "ArrowDown") setPicked(Math.min(pick + 1, shown.length - 1));
    else if (key === "ArrowUp") setPicked(Math.max(pick - 1, 0));
    else if (key === "Escape") onDismiss();
  };
  return (
    <Portal>
      <Dialog visible={visible} onDismiss={onDismiss} testID="quick-switcher" style={{ width: "100%", maxWidth: 640, alignSelf: "center" }}>
        <Dialog.Title>{t("switcher.title")}</Dialog.Title>
        <Dialog.Content>
          <TextInput
            testID="quick-switcher-field"
            label={t("switcher.field")}
            accessibilityLabel={t("switcher.field")}
            value={query}
            onChangeText={(text) => {
              setQuery(text);
              setPicked(0);
            }}
            onKeyPress={(e) => onKeyPress(e.nativeEvent.key)}
            onSubmitEditing={() => open(pick)}
            autoFocus
          />
          <View accessibilityRole="list" style={{ maxHeight: 400 }}>
            {shown.length === 0 ? (
              <Text testID="quick-switcher-empty" variant="bodyMedium">
                {t("switcher.none")}
              </Text>
            ) : (
              shown.map((entry, i) => (
                <List.Item
                  key={entry.session.id}
                  testID={`quick-switcher-row-${i}`}
                  title={entry.label}
                  titleNumberOfLines={1}
                  onPress={() => open(i)}
                  accessibilityRole="button"
                  accessibilityState={{ selected: i === pick }}
                  accessibilityLabel={entry.label}
                  style={i === pick ? { backgroundColor: theme.colors.secondaryContainer } : undefined}
                />
              ))
            )}
          </View>
        </Dialog.Content>
      </Dialog>
    </Portal>
  );
}

/** Calls `onOpen` on Ctrl+K / Cmd+K in a browser; does nothing elsewhere. */
export function useSwitcherShortcut(onOpen: () => void) {
  useEffect(() => {
    if (Platform.OS !== "web" || typeof document === "undefined") return;
    const listener = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        onOpen();
      }
    };
    document.addEventListener("keydown", listener);
    return () => document.removeEventListener("keydown", listener);
  }, [onOpen]);
}
