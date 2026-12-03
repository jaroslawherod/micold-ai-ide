// The quick switcher (#2061 US4 scenario 2, FR-040): type part of a session, worktree or project
// name, move with the arrow keys, Enter opens the picked session. Ctrl+K / Cmd+K opens it on web.
import React, { useCallback, useEffect, useMemo, useState } from "react";
import { Platform, View } from "react-native";
import { Dialog, List, Portal, Text, TextInput, useTheme } from "react-native-paper";
import type { SessionId } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { sessionLabel } from "../session/label";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { isSessionStepKey } from "./keys";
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
  const theme = useTheme();
  const snapshot = useSnapshot((s) => s.snapshot);
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState(0);
  const entries = useMemo(() => (snapshot ? switcherEntries(snapshot, (s) => sessionLabel(s, t)) : []), [snapshot, t]);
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
            onKeyPress={onKeyPress}
            onSubmitEditing={() => open(pick)}
            autoFocus
          />
          <View accessibilityRole="list">
            {shown.length === 0 ? (
              <Text testID="quick-switcher-empty" variant="bodyMedium">
                {t("switcher.none")}
              </Text>
            ) : (
              shown.slice(first, first + VISIBLE).map((entry, j) => {
                const i = first + j;
                return (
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
                );
              })
            )}
          </View>
          {shown.length > VISIBLE ? (
            <Text testID="quick-switcher-count" variant="bodySmall">
              {t("switcher.count", { shown: VISIBLE, total: shown.length })}
            </Text>
          ) : null}
        </Dialog.Content>
      </Dialog>
    </Portal>
  );
}

/** A document keydown listener on web, while mounted; `handle` returns true when it took the key. */
function useWebKeydown(handle: (e: KeyboardEvent) => boolean) {
  useEffect(() => {
    if (Platform.OS !== "web" || typeof document === "undefined") return;
    const listener = (e: KeyboardEvent) => {
      if (!e.defaultPrevented && handle(e)) e.preventDefault();
    };
    document.addEventListener("keydown", listener);
    return () => document.removeEventListener("keydown", listener);
  }, [handle]);
}

/** Calls `onOpen` on Ctrl+K / Cmd+K in a browser, unless something focused already took the key. */
export function useSwitcherShortcut(onOpen: () => void) {
  useWebKeydown(
    useCallback(
      (e: KeyboardEvent) => {
        if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey || e.key.toLowerCase() !== "k") return false;
        onOpen();
        return true;
      },
      [onOpen],
    ),
  );
}

/** Whether the key goes to a text field (not the terminal's own) or an open dialog, which keep it. */
function keptByTarget(e: KeyboardEvent): boolean {
  if (document.querySelector('[aria-modal="true"], [role="dialog"]')) return true;
  const el = e.target instanceof Element ? e.target : null;
  if (!el || el.closest(".xterm")) return false;
  return el.matches("input, textarea, select, [contenteditable='true'], [contenteditable='']");
}

/** Alt+ArrowDown / Alt+ArrowUp: the next / previous session in sidebar order (#2061 T089). */
export function useSessionStepShortcut(onStep: (step: 1 | -1) => void) {
  useWebKeydown(
    useCallback(
      (e: KeyboardEvent) => {
        if (!isSessionStepKey(e) || keptByTarget(e)) return false;
        onStep(e.key === "ArrowDown" ? 1 : -1);
        return true;
      },
      [onStep],
    ),
  );
}
