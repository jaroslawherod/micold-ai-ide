// The settings dialog (#2061 M5d, US4): each online daemon's switches, issue label mapping and Jira
// tokens, read from and saved to that daemon over `/api/ws` (contracts/settings-ws.md); after
// them, the orchestrator's own named GitHub tokens (#2126).
import React from "react";
import { ScrollView, View } from "react-native";
import { Button, Dialog, Portal, Text } from "react-native-paper";
import { ApiProvider, useApi } from "../../api/ApiProvider";
import { IntlProvider, useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { DaemonConnections } from "./DaemonConnections";
import { DaemonSettingsSection } from "./DaemonSettingsSection";
import { OrchestratorGithubTokens } from "./OrchestratorGithubTokens";

export function SettingsDialog({ visible, onDismiss }: { visible: boolean; onDismiss(): void }) {
  const t = useT();
  const api = useApi();
  const snapshot = useSnapshot((s) => s.snapshot);
  const known = snapshot?.daemons ?? [];
  const daemons = known.filter((d) => d.status === "online");
  return (
    <Portal>
      <Dialog visible={visible} onDismiss={onDismiss} testID="settings-dialog" style={{ width: "100%", maxWidth: 640, alignSelf: "center", maxHeight: "90%" }}>
        <Dialog.Title>{t("settings.title")}</Dialog.Title>
        <Dialog.ScrollArea>
          {/* A dialog renders in the Paper portal, outside the app's providers: give the sections theirs again. */}
          <IntlProvider>
            <ApiProvider api={api}>
              <ScrollView>
                <View style={{ gap: spacing.lg, paddingVertical: spacing.sm }}>
                  <DaemonConnections daemons={known} />
                  {daemons.length === 0 ? <Text variant="bodyMedium">{t("settings.noDaemon")}</Text> : null}
                  {daemons.map((d) => (
                    <DaemonSettingsSection key={d.id} daemon={d} projects={(snapshot?.projects ?? []).filter((p) => p.daemonId === d.id && !p.clone)} />
                  ))}
                  <OrchestratorGithubTokens />
                </View>
              </ScrollView>
            </ApiProvider>
          </IntlProvider>
        </Dialog.ScrollArea>
        <Dialog.Actions>
          <Button onPress={onDismiss} accessibilityLabel={t("common.close")}>
            {t("common.close")}
          </Button>
        </Dialog.Actions>
      </Dialog>
    </Portal>
  );
}
