// Adding a project (#2061 US2 scenario 1): a daemon that is online and a repository path on it. The
// orchestrator checks that the path is a git repository's root; a refusal is shown translated and
// the form stays open. The project reaches the sidebar through the feed.
import React, { useEffect, useMemo, useState } from "react";
import { View } from "react-native";
import { Button, Dialog, Portal, Text, TextInput } from "react-native-paper";
import { useApi } from "../../api/ApiProvider";
import { Choice } from "../../components/Choice";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useSnapshot } from "../sidebar/SnapshotProvider";
import { isStale } from "../sidebar/store";
import { useRequest } from "./useRequest";

export function AddProjectDialog({ onDismiss, onAdded }: { onDismiss(): void; onAdded(): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const snapshot = useSnapshot((s) => s.snapshot);
  const connection = useSnapshot((s) => s.connection);
  const daemons = useMemo(() => snapshot?.daemons.filter((d) => d.status === "online" && !isStale(d.status, connection)) ?? [], [snapshot, connection]);
  const [picked, setPicked] = useState<string | undefined>(undefined);
  // The first daemon is checked by default and pinned like a pick: a daemon that went offline is not
  // swapped for another, since the path belongs to its machine.
  const first = daemons[0]?.id;
  useEffect(() => {
    if (picked === undefined && first !== undefined) setPicked(first);
  }, [picked, first]);
  const daemon = daemons.find((d) => d.id === (picked ?? first));
  const [path, setPath] = useState("");
  const { busy, failure, run } = useRequest();
  const dismiss = () => {
    if (!busy) onDismiss();
  };
  const add = () => {
    if (!daemon || busy || path.trim() === "") return;
    run(() => orchestrator.addProject(daemon.id, path.trim()), onAdded);
  };
  return (
    <Portal>
      <Dialog visible onDismiss={dismiss} testID="add-project-dialog" style={{ width: "100%", maxWidth: 560, alignSelf: "center" }}>
        <Dialog.Title>{t("project.add.title")}</Dialog.Title>
        <Dialog.Content style={{ gap: spacing.sm }}>
          {daemons.length === 0 ? <Text variant="bodyMedium">{t("project.add.noDaemon")}</Text> : null}
          {daemons.length > 0 && !daemon ? <Text variant="bodyMedium">{t("project.add.daemonGone")}</Text> : null}
          {daemons.length > 1 || (daemons.length > 0 && !daemon) ? (
            <>
              <Text variant="labelLarge">{t("project.add.daemon")}</Text>
              <View accessibilityRole="radiogroup">
                {daemons.map((d) => (
                  <Choice key={d.id} checked={d.id === daemon?.id} onPress={() => setPicked(d.id)} label={d.name} />
                ))}
              </View>
            </>
          ) : null}
          <TextInput
            testID="add-project-path"
            label={t("project.add.path")}
            accessibilityLabel={t("project.add.path")}
            value={path}
            onChangeText={setPath}
            onSubmitEditing={add}
            disabled={busy || !daemon}
            autoCapitalize="none"
            autoCorrect={false}
            autoFocus
          />
          <Text variant="bodySmall">{t("project.add.hint")}</Text>
          {failure ? (
            <Text accessibilityRole="alert" variant="bodySmall">
              {t(failure)}
            </Text>
          ) : null}
        </Dialog.Content>
        <Dialog.Actions>
          <Button testID="add-project-cancel" onPress={dismiss} disabled={busy} accessibilityLabel={t("common.cancel")}>
            {t("common.cancel")}
          </Button>
          <Button onPress={add} disabled={busy || !daemon || path.trim() === ""} accessibilityLabel={t("project.add.confirm")}>
            {t("project.add.confirm")}
          </Button>
        </Dialog.Actions>
      </Dialog>
    </Portal>
  );
}
