// Two terminal sessions side by side in the content pane (#2061 M5g2, T153, ledger D13). The active
// pane is always the session the route names, so the header, Back/Forward and the view report act
// on it unchanged; the other pane opens its session when the user presses on it or types into it. Every kept terminal is
// mounted in one row in kept order, so no xterm moves when the active pane changes. Opening a session
// pushes a route that mounts the content pane anew, so the pair lives in a store, not in its state.
import React, { useState } from "react";
import { View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import { AppButton } from "../../ui/AppButton";
import { AppDialog, AppDialogScroll } from "../../ui/AppDialog";
import { ReadOnlyNotice } from "../../ui/ReadOnlyNotice";
import { WhenMayChange } from "../../ui/WhenMayChange";
import type { DaemonId, DaemonStatus, Session, SessionId, Snapshot } from "@micold/protocol";
import { create } from "zustand";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import type { OverflowMenuItem } from "../../ui/OverflowMenu";
import { TerminalPasteAction } from "./terminal/paste";
import { TerminalView } from "./terminal/TerminalView";
import type { KeptTerminal } from "./keptTerminals";
import { sessionLabel } from "./label";

/** The two sessions shown side by side, in the order they were paired. */
export type PanePair = readonly [SessionId, SessionId];

/** The pair shown side by side, for this page's life. */
export const usePanePair = create<{ pair: PanePair | null; setPair: (pair: PanePair | null) => void }>((set) => ({
  pair: null,
  setPair: (pair) => set({ pair }),
}));

/** The daemon a listed session runs on. */
export function sessionDaemon(snapshot: Snapshot | null | undefined, id: SessionId): DaemonId | undefined {
  const session = snapshot?.sessions.find((s) => s.id === id);
  const location = snapshot?.locations.find((l) => l.id === session?.locationId);
  return snapshot?.projects.find((p) => p.id === location?.projectId)?.daemonId;
}

/** The session shown beside `open`: the other of `pair` while `open` is in it and both are listed terminal sessions. */
export function companionOf(pair: PanePair | null, open: SessionId, sessions: readonly Session[] | undefined): Session | undefined {
  if (!pair || !pair.includes(open)) return undefined;
  const terminal = (id: SessionId) => sessions?.find((s) => s.id === id && s.kind === "terminal");
  if (!terminal(open)) return undefined;
  return terminal(pair[0] === open ? pair[1] : pair[0]);
}

/** Choosing the session to put beside the open one (the top bar's menu, 3069 FR-008). */
export function SideBySideDialog({ visible, others, onPick, onDismiss }: { visible: boolean; others: readonly Session[]; onPick: (id: SessionId) => void; onDismiss: () => void }) {
  const t = useT();
  return (
    <AppDialog
      visible={visible}
      onDismiss={onDismiss}
      title={t("terminal.split.title")}
      testID="terminal-split-dialog"
      actions={<AppButton testID="terminal-split-cancel" label={t("common.cancel")} onPress={onDismiss} />}
    >
      <AppDialogScroll maxHeight={360}>
        {others.map((s) => (
          <View key={s.id} style={{ alignItems: "flex-start" }}>
            <AppButton
              testID="terminal-split-choice"
              label={sessionLabel(s, t)}
              onPress={() => {
                onDismiss();
                onPick(s.id);
              }}
            />
          </View>
        ))}
      </AppDialogScroll>
    </AppDialog>
  );
}

/** The menu item that puts two terminals side by side, or takes the second away, and its dialog. */
export function useSideBySide({ offered, others, split, onPick, onClose }: { offered: boolean; others: readonly Session[]; split: boolean; onPick: (id: SessionId) => void; onClose: () => void }): { items: OverflowMenuItem[]; dialog: React.ReactNode } {
  const t = useT();
  const [open, setOpen] = useState(false);
  const items: OverflowMenuItem[] = !offered
    ? []
    : split
      ? [{ id: "terminal-split-close", label: t("terminal.split.close"), icon: "view-split-vertical", onPress: onClose }]
      : others.length > 0
        ? [{ id: "terminal-split-open", label: t("terminal.split.open"), icon: "view-split-vertical", onPress: () => setOpen(true) }]
        : [];
  return { items, dialog: offered && !split ? <SideBySideDialog visible={open} others={others} onPick={onPick} onDismiss={() => setOpen(false)} /> : null };
}

interface PanesProps {
  kept: readonly KeptTerminal[];
  /** The route's session when it is a terminal session: the active pane. */
  active: SessionId | undefined;
  companion: Session | undefined;
  sessions: readonly Session[] | undefined;
  /** The status of a daemon, undefined while it is not listed. */
  daemonStatus: (daemon: DaemonId) => DaemonStatus | undefined;
  focus: boolean;
  onOpenSession?: (id: SessionId) => void;
}

/** The kept terminals: the active one shown, and the companion beside it when there is one. */
export function TerminalPanes({ kept, active, companion, sessions, daemonStatus, focus, onOpenSession }: PanesProps) {
  const t = useT();
  const theme = useTheme();
  const split = !!active && !!companion;
  const anyShown = kept.some((v) => v.id === active);
  return (
    <View testID="terminal-panes" accessibilityLabel={split ? t("terminal.panes.label") : undefined} style={anyShown ? { flex: 1, minHeight: 0, flexDirection: "row", gap: spacing.md } : { display: "none" }}>
      {kept.map((v) => {
        const isActive = v.id === active;
        const shown = isActive || (split && v.id === companion?.id);
        const session = sessions?.find((s) => s.id === v.id);
        const name = session ? sessionLabel(session, t) : "";
        const activate = isActive || !onOpenSession ? undefined : () => onOpenSession(v.id);
        const frame = split ? { borderWidth: 2, borderRadius: 4, padding: spacing.xs, borderColor: isActive ? theme.colors.primary : theme.colors.outlineVariant } : {};
        return (
          <View key={v.id} testID="terminal-pane" style={shown ? { flex: 1, minWidth: 0, gap: spacing.xs, ...frame } : { display: "none" }}>
            {split && shown ? (
              isActive ? (
                <Text testID="terminal-pane-active" variant="labelMedium" numberOfLines={1} style={{ color: theme.colors.primary }}>
                  {t("terminal.pane.active", { name })}
                </Text>
              ) : (
                // The session header's Paste reaches the active pane only, so the companion has its own
                // (Review A M1b F5).
                <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
                  <Button testID="terminal-pane-activate" mode="text" compact onPress={activate} accessibilityLabel={t("terminal.pane.activate", { name })} style={{ alignSelf: "flex-start" }}>
                    {t("terminal.pane.activate", { name })}
                  </Button>
                  <WhenMayChange>
                    <TerminalPasteAction sessionId={v.id} />
                  </WhenMayChange>
                </View>
              )
            ) : null}
            {/* A viewer reads no terminal (#1736 FR-004): no stream is opened, a notice stands in. */}
            <WhenMayChange fallback={<ReadOnlyNotice reason="terminal" />}>
              <TerminalView daemon={v.daemon} sessionId={v.id} active={shown} focus={isActive && focus} daemonStatus={daemonStatus(v.daemon) ?? "offline"} {...(shown && activate ? { onFocusIn: activate } : {})} />
            </WhenMayChange>
          </View>
        );
      })}
    </View>
  );
}
