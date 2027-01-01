// The orchestrator's named GitHub tokens (#2126, US1, contracts/client-api.md): list names, owners
// and whether each value is saved; add, replace and remove. A value goes one way: its field is
// cleared once saved, and no answer carries it back. Removing a token projects are mapped to asks
// first, naming them. The Projects section maps projects to tokens (M4; its own section since #2277 M2).
import React, { createContext, useCallback, useContext, useState, type ReactNode } from "react";
import { View } from "react-native";
import type { GithubTokenEntry } from "@micold/protocol";
import { AppButton, AppText, AppTextField, ReadNote } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { SecretInput } from "../../ui/SecretInput";
import { SettingsCard } from "../../ui/SettingsCard";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useEnsured, useLazyRead, type Read } from "../../platform/api/useRead";
import { useRequest } from "../../platform/api/useRequest";
import { MigrationNotice } from "./MigrationNotice";
import { OrchestratorProjects } from "../workspaces/OrchestratorProjects";

const TokensContext = createContext<Read<GithubTokenEntry[]> | null>(null);

/**
 * The orchestrator's token list, one for the page (#2277 M2): the Tokens card edits it and the Projects
 * section maps projects to it, so a change in one shows in the other. It is read when one of them is first
 * shown (#3109 FR-006).
 */
export function OrchestratorTokensProvider({ children }: { children: ReactNode }) {
  const { orchestrator } = useApi();
  const tokens = useLazyRead(useCallback(() => orchestrator.listGithubTokens(), [orchestrator]));
  return <TokensContext.Provider value={tokens}>{children}</TokensContext.Provider>;
}

function useOrchestratorTokens(): Read<GithubTokenEntry[]> {
  const tokens = useContext(TokensContext);
  if (!tokens) throw new Error("OrchestratorTokensProvider is missing");
  useEnsured(tokens);
  return tokens;
}

/**
 * Settings › Projects: the registry's projects, each its own card, once the token list is read. When
 * it cannot be read the projects still show, with no token to map them to, under the reason.
 */
export function OrchestratorProjectsSection({ focus }: { focus?: string | undefined }) {
  const t = useT();
  const read = useOrchestratorTokens();
  return (
    <>
      <ReadNote read={read} name={t("settings.orchestratorTokens.title")} testID="settings-projects-tokens" />
      {read.value || read.failure ? <OrchestratorProjects tokens={read.value ?? NO_TOKENS} onTokens={read.set} focus={focus} /> : null}
    </>
  );
}

const NO_TOKENS: GithubTokenEntry[] = [];

type Confirm = { token: GithubTokenEntry; projects: string[] };

export function OrchestratorGithubTokens({ weight }: { weight?: number }) {
  const t = useT();
  const { orchestrator } = useApi();
  const read = useOrchestratorTokens();
  const { value: tokens, set: setTokens } = read;
  const [name, setName] = useState("");
  const [value, setValue] = useState("");
  const [owner, setOwner] = useState("");
  const [replacing, setReplacing] = useState<string | null>(null);
  const [newValue, setNewValue] = useState("");
  const [newOwner, setNewOwner] = useState("");
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  const { busy, failure, run } = useRequest();
  const add = () =>
    run(
      () => orchestrator.addGithubToken(name, value, owner.trim() === "" ? null : owner),
      (list) => {
        setTokens(list);
        setName("");
        setValue("");
        setOwner("");
      },
    );
  const startReplace = (token: GithubTokenEntry) => {
    setReplacing(token.id);
    setNewValue("");
    setNewOwner(token.owner ?? "");
  };
  const replace = (token: GithubTokenEntry) =>
    run(
      () => orchestrator.replaceGithubToken(token.id, newValue, newOwner.trim() === "" ? null : newOwner),
      (list) => {
        setTokens(list);
        setReplacing(null);
        setNewValue("");
      },
    );
  const remove = (token: GithubTokenEntry, confirmed: boolean) =>
    run(
      () => orchestrator.removeGithubToken(token.id, confirmed),
      (removal) => {
        if (removal.kind === "confirm") {
          setConfirm({ token, projects: removal.projects });
          return;
        }
        setConfirm(null);
        setTokens(removal.tokens);
      },
    );
  return (
    <SettingsCard weight={weight} testID="settings-orchestrator-tokens" title={t("settings.orchestratorTokens.title")} description={t("settings.orchestratorTokens.hint")}>
      <AppText role="caption" tone="muted" testID="settings-orchestrator-tokens-security">
        {t("settings.orchestratorTokens.security")}
      </AppText>
      {tokens ? <MigrationNotice tokens={tokens} /> : null}
      <ReadNote read={read} name={t("settings.orchestratorTokens.title")} testID="settings-orchestrator-tokens" />
      {tokens?.length === 0 ? <AppText>{t("settings.orchestratorTokens.empty")}</AppText> : null}
      {(tokens ?? []).map((token) => (
        <View key={token.id} testID={`orchestrator-token-${token.name}`} style={{ gap: spacing.xs }}>
          <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
            <View style={{ flex: 1 }}>
              <AppText>
                {token.name}
                {token.owner ? ` · ${t("settings.orchestratorTokens.ownerOf", { owner: token.owner })}` : ""}
                {` · ${t(token.saved ? "settings.orchestratorTokens.saved" : "settings.orchestratorTokens.missing")}`}
              </AppText>
            </View>
            <AppButton label={t("settings.orchestratorTokens.replaceAction")} disabled={busy} onPress={() => startReplace(token)} accessibilityLabel={t("settings.orchestratorTokens.replace", { name: token.name })} />
            <AppButton label={t("common.remove")} disabled={busy} onPress={() => remove(token, false)} accessibilityLabel={t("settings.orchestratorTokens.remove", { name: token.name })} />
          </View>
          {token.mappedProjects.length > 0 ? (
            <AppText role="caption" tone="muted">{t("settings.orchestratorTokens.usedBy", { projects: token.mappedProjects.join(", ") })}</AppText>
          ) : null}
          {replacing === token.id ? (
            <View style={{ gap: spacing.xs }}>
              <SecretInput label={t("settings.orchestratorTokens.newValue", { name: token.name })} value={newValue} onChangeText={setNewValue} disabled={busy} />
              <AppTextField label={t("settings.orchestratorTokens.newOwner", { name: token.name })} value={newOwner} onChangeText={setNewOwner} autoCapitalize="none" autoCorrect={false} disabled={busy} />
              <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: spacing.sm }}>
                <AppButton label={t("common.cancel")} disabled={busy} onPress={() => setReplacing(null)} />
                <AppButton label={t("settings.save")} emphasis="tonal" disabled={busy || newValue.trim() === ""} onPress={() => replace(token)} accessibilityLabel={t("settings.orchestratorTokens.saveReplace", { name: token.name })} />
              </View>
            </View>
          ) : null}
          {confirm?.token.id === token.id ? (
            <View accessibilityRole="alert" testID="orchestrator-token-confirm" style={{ gap: spacing.xs }}>
              <AppText>{t("settings.orchestratorTokens.confirm", { name: token.name, projects: confirm.projects.join(", ") })}</AppText>
              <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: spacing.sm }}>
                <AppButton label={t("common.cancel")} disabled={busy} onPress={() => setConfirm(null)} />
                <AppButton label={t("settings.orchestratorTokens.confirmAction")} emphasis="destructive" disabled={busy} onPress={() => remove(token, true)} />
              </View>
            </View>
          ) : null}
        </View>
      ))}
      <AppTextField label={t("settings.orchestratorTokens.name")} value={name} onChangeText={setName} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <SecretInput label={t("settings.orchestratorTokens.value")} value={value} onChangeText={setValue} disabled={busy} testID="orchestrator-token-value" />
      <AppTextField label={t("settings.orchestratorTokens.owner")} value={owner} onChangeText={setOwner} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <AppButton label={t("settings.orchestratorTokens.add")} emphasis="tonal" disabled={busy || name.trim() === "" || value.trim() === ""} onPress={add} />
      </View>
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(failure)}
        </AppText>
      ) : null}
    </SettingsCard>
  );
}
