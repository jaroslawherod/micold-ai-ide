// The add form for a provisioned daemon (#1957 US1, FR-001): kind, name, image, resources, storage,
// an optional project repository and the secrets it may receive. It checks what it can itself and
// shows the orchestrator's refusals (a bad field, a taken name) beside the field. The dialog's
// content renders outside the caller's providers, so it holds only elements built here.
import React, { useState } from "react";
import { View } from "react-native";
import { Button, Dialog, Text, TextInput } from "react-native-paper";
import type { KindSettings, ProvisionerKind } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { AppDialog } from "../../ui/AppDialog";
import { ChoiceGroup } from "../../ui/ChoiceGroup";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";

type AllowedSecret = NonNullable<KindSettings["allowed_secrets"]>[number];
const MIB = 1024 * 1024;
const FIELDS = ["name", "image", "cpu_milli", "memory_bytes", "storage_size", "storage_class", "project_repo", "allowed_secrets"] as const;
type Field = (typeof FIELDS)[number];
type Errors = Partial<Record<Field, string>>;

/** One line per secret: `sign_in:<cli>` or `registry_pull:<name>`; `null` for a line that is neither. */
function parseSecrets(text: string): AllowedSecret[] | null {
  const out: AllowedSecret[] = [];
  for (const line of text.split("\n").map((l) => l.trim()).filter(Boolean)) {
    const [kind, ...rest] = line.split(":");
    const value = rest.join(":").trim();
    if (!value) return null;
    if (kind === "sign_in") out.push({ kind: "sign_in", cli: value });
    else if (kind === "registry_pull") out.push({ kind: "registry_pull", name: value });
    else return null;
  }
  return out;
}

const wholeNumber = (text: string) => (/^\d+$/.test(text.trim()) && Number(text) > 0 ? Number(text) : null);

/** `edit`: change this stopped daemon instead of adding one. Its settings are not readable through the API, so every field starts empty and the dialog says so. */
export function AddDaemonDialog({ kinds, onClose, edit }: { kinds: readonly ProvisionerKind[]; onClose(): void; edit?: { id: string; name: string; kind: string } }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run } = useRequest();
  const [kind, setKind] = useState<string>(edit?.kind ?? kinds[0]?.kind ?? "kubernetes");
  const [text, setText] = useState<Record<string, string>>({ name: edit?.name ?? "", image: "", cpu: "", memory: "", storageSize: "", storageClass: "", repo: "", secrets: "" });
  const [errors, setErrors] = useState<Errors>({});
  const set = (key: string) => (value: string) => setText((prev) => ({ ...prev, [key]: value }));
  const submit = () => {
    const found: Errors = {};
    const required = t("provisioned.add.required");
    if (!text.name!.trim()) found.name = required;
    if (!text.image!.trim()) found.image = required;
    if (!text.storageSize!.trim()) found.storage_size = required;
    const cpu = wholeNumber(text.cpu!);
    const memory = wholeNumber(text.memory!);
    if (cpu === null) found.cpu_milli = t("provisioned.add.number");
    if (memory === null) found.memory_bytes = t("provisioned.add.number");
    const secrets = parseSecrets(text.secrets!);
    if (secrets === null) found.allowed_secrets = t("provisioned.add.secretsInvalid");
    setErrors(found);
    if (Object.keys(found).length > 0) return;
    const settings: KindSettings = {
      kind: "kubernetes",
      image: text.image!.trim(),
      cpu_milli: cpu!,
      memory_bytes: memory! * MIB,
      storage_size: text.storageSize!.trim(),
      ...(text.storageClass!.trim() ? { storage_class: text.storageClass!.trim() } : {}),
      ...(text.repo!.trim() ? { project_repo: text.repo!.trim() } : {}),
      allowed_secrets: secrets!,
    };
    run(
      () => (edit ? orchestrator.editProvisionedDaemon(edit.id, settings) : orchestrator.addProvisionedDaemon(text.name!.trim(), settings)),
      (result) => {
        if (result.outcome === "saved") return onClose();
        if (result.outcome === "name_in_use") return setErrors({ name: t("provisioned.add.nameInUse") });
        const refused: Errors = {};
        for (const f of result.fields) refused[(FIELDS as readonly string[]).includes(f.field) ? (f.field as Field) : "name"] = t("provisioned.add.invalid", { reason: f.reason });
        setErrors(refused);
      },
    );
  };
  const input = (key: string, field: Field, label: MessageId, opts: { multiline?: boolean; numeric?: boolean } = {}) => (
    <View key={key} style={{ gap: spacing.xs }}>
      <TextInput
        label={t(label)}
        accessibilityLabel={t(label)}
        value={text[key]}
        onChangeText={set(key)}
        autoCapitalize="none"
        autoCorrect={false}
        disabled={busy || (key === "name" && edit !== undefined)}
        error={Boolean(errors[field])}
        multiline={opts.multiline}
        keyboardType={opts.numeric ? "numeric" : "default"}
      />
      {errors[field] ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID={`add-daemon-error-${field === "cpu_milli" ? "cpu" : field === "memory_bytes" ? "memory" : field}`}>
          {errors[field]}
        </Text>
      ) : null}
    </View>
  );
  return (
    <AppDialog visible onDismiss={onClose} busy={busy} testID="add-daemon-dialog">
      <Dialog.Title>{edit ? t("provisioned.edit.title", { name: edit.name }) : t("provisioned.add.title")}</Dialog.Title>
      <Dialog.ScrollArea>
        <View style={{ gap: spacing.sm, paddingVertical: spacing.sm }}>
          {edit ? <Text variant="bodySmall" testID="edit-daemon-note">{t("provisioned.edit.note")}</Text> : null}
          {kinds.length > 1 && !edit ? <ChoiceGroup label={t("provisioned.add.kind")} value={kind} options={kinds.map((k) => ({ value: k.kind, label: t(`provisioned.add.kind.${k.kind}` as MessageId) }))} onChange={setKind} /> : null}
          {input("name", "name", "provisioned.add.name")}
          {input("image", "image", "provisioned.add.image")}
          {input("cpu", "cpu_milli", "provisioned.add.cpu", { numeric: true })}
          {input("memory", "memory_bytes", "provisioned.add.memory", { numeric: true })}
          {input("storageSize", "storage_size", "provisioned.add.storageSize")}
          {input("storageClass", "storage_class", "provisioned.add.storageClass")}
          {input("repo", "project_repo", "provisioned.add.repo")}
          {input("secrets", "allowed_secrets", "provisioned.add.secrets", { multiline: true })}
          <Text variant="bodySmall">{t("provisioned.add.secretsHelp")}</Text>
          {failure ? (
            <Text accessibilityRole="alert" variant="bodySmall">
              {t(failure)}
            </Text>
          ) : null}
        </View>
      </Dialog.ScrollArea>
      <Dialog.Actions>
        <Button onPress={onClose} disabled={busy} accessibilityLabel={t("common.cancel")}>
          {t("common.cancel")}
        </Button>
        <Button onPress={submit} disabled={busy} accessibilityLabel={edit ? t("provisioned.edit.submit") : t("provisioned.add.submit")}>
          {edit ? t("provisioned.edit.submit") : t("provisioned.add.submit")}
        </Button>
      </Dialog.Actions>
    </AppDialog>
  );
}
