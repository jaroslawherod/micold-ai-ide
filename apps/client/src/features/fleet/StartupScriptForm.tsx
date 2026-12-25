// Editing a daemon's start script (#2061 M6a3b): its text, kept by the daemon beside its
// configuration file, or a path on the daemon's machine, and how it runs. The daemon writes its own
// `[startup]` table; the script runs at its next start, never on save. `env_file` is not here: only
// the machine's owner sets it, and a save keeps it.
import React, { useState } from "react";
import { View } from "react-native";
import { Button, SegmentedButtons, Switch, Text, TextInput } from "react-native-paper";
import type { DaemonId, DaemonStartupScript, StartupScript } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";

/** The daemon's own bounds for `startup.timeout_secs` (V13). */
const MAX_TIMEOUT_SECS = 3600;

export function StartupScriptForm({ daemon, initial, onDone, onCancel }: { daemon: DaemonId; initial?: StartupScript; onDone: (saved: DaemonStartupScript) => void; onCancel: () => void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const [kind, setKind] = useState<"inline" | "file">(initial?.source.kind ?? "inline");
  const [text, setText] = useState(initial?.source.kind === "inline" ? initial.source.text : "");
  const [path, setPath] = useState(initial?.source.kind === "file" ? initial.source.path : "");
  const [shell, setShell] = useState(initial?.shell ?? "");
  const [timeout, setTimeoutText] = useState(initial?.timeoutSecs != null ? String(initial.timeoutSecs) : "");
  const [onFailure, setOnFailure] = useState<StartupScript["onFailure"]>(initial?.onFailure ?? "refuse");
  const [run, setRun] = useState<StartupScript["run"]>(initial?.run ?? "every_start");
  const [exportEnv, setExportEnv] = useState(initial?.exportEnv ?? true);
  const { busy, failure, run: request } = useRequest();
  const seconds = timeout.trim() === "" ? undefined : /^\d+$/.test(timeout.trim()) ? Number(timeout.trim()) : NaN;
  const timeoutInvalid = seconds !== undefined && !(seconds >= 1 && seconds <= MAX_TIMEOUT_SECS);
  const empty = kind === "inline" ? text.trim() === "" : path.trim() === "";
  const save = () => {
    if (timeoutInvalid || empty) return;
    const script: StartupScript = {
      source: kind === "inline" ? { kind: "inline", text } : { kind: "file", path: path.trim() },
      onFailure,
      run,
      exportEnv,
    };
    if (shell.trim() !== "") script.shell = shell.trim();
    if (seconds !== undefined) script.timeoutSecs = seconds;
    request(() => orchestrator.setStartupScript(daemon, script), onDone);
  };
  const remove = () => request(() => orchestrator.setStartupScript(daemon, null), onDone);
  return (
    <View testID={`startup-form-${daemon}`} style={{ gap: spacing.xs }}>
      <Text variant="labelMedium">{t("settings.startup.form.source")}</Text>
      <SegmentedButtons
        density="small"
        value={kind}
        onValueChange={(v) => setKind(v as "inline" | "file")}
        buttons={[
          { value: "inline", label: t("settings.startup.form.inline"), testID: "startup-source-inline", disabled: busy },
          { value: "file", label: t("settings.startup.form.file"), testID: "startup-source-file", disabled: busy },
        ]}
      />
      {kind === "inline" ? (
        <TextInput
          label={t("settings.startup.form.text")}
          accessibilityLabel={t("settings.startup.form.text")}
          value={text}
          onChangeText={setText}
          multiline
          numberOfLines={8}
          autoCapitalize="none"
          autoCorrect={false}
          disabled={busy}
          style={{ fontFamily: "monospace" }}
        />
      ) : (
        <TextInput label={t("settings.startup.form.path")} accessibilityLabel={t("settings.startup.form.path")} value={path} onChangeText={setPath} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      )}
      <TextInput label={t("settings.startup.form.shell")} accessibilityLabel={t("settings.startup.form.shell")} value={shell} onChangeText={setShell} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <TextInput
        label={t("settings.startup.form.timeout")}
        accessibilityLabel={t("settings.startup.form.timeout")}
        value={timeout}
        onChangeText={setTimeoutText}
        keyboardType="number-pad"
        error={timeoutInvalid}
        disabled={busy}
      />
      {timeoutInvalid ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("settings.startup.form.timeoutInvalid")}
        </Text>
      ) : null}
      <Text variant="labelMedium">{t("settings.startup.form.onFailure")}</Text>
      <SegmentedButtons
        density="small"
        value={onFailure}
        onValueChange={(v) => setOnFailure(v as StartupScript["onFailure"])}
        buttons={[
          { value: "refuse", label: t("settings.startup.form.onFailure.refuse"), testID: "startup-on-failure-refuse", disabled: busy },
          { value: "warn", label: t("settings.startup.form.onFailure.warn"), testID: "startup-on-failure-warn", disabled: busy },
        ]}
      />
      <Text variant="labelMedium">{t("settings.startup.form.run")}</Text>
      <SegmentedButtons
        density="small"
        value={run}
        onValueChange={(v) => setRun(v as StartupScript["run"])}
        buttons={[
          { value: "every_start", label: t("settings.startup.form.run.everyStart"), testID: "startup-run-every-start", disabled: busy },
          { value: "once_per_container", label: t("settings.startup.form.run.oncePerContainer"), testID: "startup-run-once", disabled: busy },
        ]}
      />
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <Text variant="bodyMedium" style={{ flex: 1 }}>
          {t("settings.startup.form.exportEnv")}
        </Text>
        <Switch value={exportEnv} disabled={busy} onValueChange={setExportEnv} accessibilityLabel={t("settings.startup.form.exportEnv")} />
      </View>
      <Text variant="bodySmall">{t("settings.startup.form.nextStart")}</Text>
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("settings.saveFailed", { reason: t(failure) })}
        </Text>
      ) : null}
      <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: spacing.xs }}>
        <Button compact disabled={busy} onPress={onCancel}>
          {t("common.cancel")}
        </Button>
        {initial ? (
          <Button compact disabled={busy} onPress={remove} accessibilityLabel={t("settings.startup.form.remove")}>
            {t("settings.startup.form.remove")}
          </Button>
        ) : null}
        <Button compact mode="contained" disabled={busy || empty || timeoutInvalid} onPress={save} accessibilityLabel={t("settings.startup.form.save")}>
          {t("settings.save")}
        </Button>
      </View>
    </View>
  );
}
