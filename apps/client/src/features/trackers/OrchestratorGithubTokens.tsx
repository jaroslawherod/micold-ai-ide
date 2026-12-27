// The orchestrator's named GitHub tokens (#2126, US1, contracts/client-api.md): list names, owners
// and whether each value is saved; add, replace and remove. A value goes one way: its field is
// cleared once saved, and no answer carries it back. Removing a token projects are mapped to asks
// first, naming them. The Projects section maps projects to tokens (M4; its own section since #2277 M2).
import React, { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import type { GithubTokenEntry } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { SecretInput } from "../../ui/SecretInput";
import { SettingsCard } from "../../ui/SettingsCard";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../../platform/api/errors";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { MigrationNotice } from "./MigrationNotice";
import { OrchestratorProjects } from "../workspaces/OrchestratorProjects";

type TokensState = {
  tokens: GithubTokenEntry[] | undefined;
  setTokens(tokens: GithubTokenEntry[]): void;
  loadFailure: MessageId | null;
};

const TokensContext = createContext<TokensState | null>(null);

/**
 * The orchestrator's token list, read once for the page (#2277 M2): the Tokens card edits it and the
 * Projects section maps projects to it, so a change in one shows in the other.
 */
export function OrchestratorTokensProvider({ children }: { children: ReactNode }) {
  const { orchestrator } = useApi();
  const [tokens, setTokens] = useState<GithubTokenEntry[] | undefined>();
  const [loadFailure, setLoadFailure] = useState<MessageId | null>(null);
  useEffect(() => {
    let current = true;
    orchestrator.listGithubTokens().then(
      (list) => current && setTokens(list),
      (err: unknown) => current && setLoadFailure(errorKeyOf(err)),
    );
    return () => {
      current = false;
    };
  }, [orchestrator]);
  return <TokensContext.Provider value={{ tokens, setTokens, loadFailure }}>{children}</TokensContext.Provider>;
}

function useOrchestratorTokens(): TokensState {
  const state = useContext(TokensContext);
  if (!state) throw new Error("OrchestratorTokensProvider is missing");
  return state;
}

/**
 * Settings › Projects: the registry's projects, each its own card, once the token list is read. When
 * it cannot be read the projects still show, with no token to map them to (the Tokens card says why).
 */
export function OrchestratorProjectsSection() {
  const { tokens, setTokens, loadFailure } = useOrchestratorTokens();
  return tokens || loadFailure ? <OrchestratorProjects tokens={tokens ?? NO_TOKENS} onTokens={setTokens} /> : null;
}

const NO_TOKENS: GithubTokenEntry[] = [];

type Confirm = { token: GithubTokenEntry; projects: string[] };

export function OrchestratorGithubTokens() {
  const t = useT();
  const { orchestrator } = useApi();
  const { tokens, setTokens, loadFailure } = useOrchestratorTokens();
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
    <SettingsCard testID="settings-orchestrator-tokens" title={t("settings.orchestratorTokens.title")} description={t("settings.orchestratorTokens.hint")}>
      <Text variant="bodySmall" testID="settings-orchestrator-tokens-security">
        {t("settings.orchestratorTokens.security")}
      </Text>
      {tokens ? <MigrationNotice tokens={tokens} /> : null}
      {tokens?.length === 0 ? <Text variant="bodyMedium">{t("settings.orchestratorTokens.empty")}</Text> : null}
      {(tokens ?? []).map((token) => (
        <View key={token.id} testID={`orchestrator-token-${token.name}`} style={{ gap: spacing.xs }}>
          <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
            <Text variant="bodyMedium" style={{ flex: 1 }}>
              {token.name}
              {token.owner ? ` · ${t("settings.orchestratorTokens.ownerOf", { owner: token.owner })}` : ""}
              {` · ${t(token.saved ? "settings.orchestratorTokens.saved" : "settings.orchestratorTokens.missing")}`}
            </Text>
            <Button compact disabled={busy} onPress={() => startReplace(token)} accessibilityLabel={t("settings.orchestratorTokens.replace", { name: token.name })}>
              {t("settings.orchestratorTokens.replaceAction")}
            </Button>
            <Button compact disabled={busy} onPress={() => remove(token, false)} accessibilityLabel={t("settings.orchestratorTokens.remove", { name: token.name })}>
              {t("common.remove")}
            </Button>
          </View>
          {token.mappedProjects.length > 0 ? (
            <Text variant="labelSmall">{t("settings.orchestratorTokens.usedBy", { projects: token.mappedProjects.join(", ") })}</Text>
          ) : null}
          {replacing === token.id ? (
            <View style={{ gap: spacing.xs }}>
              <SecretInput label={t("settings.orchestratorTokens.newValue", { name: token.name })} value={newValue} onChangeText={setNewValue} disabled={busy} />
              <TextInput
                label={t("settings.orchestratorTokens.newOwner", { name: token.name })}
                accessibilityLabel={t("settings.orchestratorTokens.newOwner", { name: token.name })}
                value={newOwner}
                onChangeText={setNewOwner}
                autoCapitalize="none"
                autoCorrect={false}
                disabled={busy}
              />
              <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: spacing.sm }}>
                <Button compact disabled={busy} onPress={() => setReplacing(null)}>
                  {t("common.cancel")}
                </Button>
                <Button compact disabled={busy || newValue.trim() === ""} onPress={() => replace(token)} accessibilityLabel={t("settings.orchestratorTokens.saveReplace", { name: token.name })}>
                  {t("settings.save")}
                </Button>
              </View>
            </View>
          ) : null}
          {confirm?.token.id === token.id ? (
            <View accessibilityRole="alert" testID="orchestrator-token-confirm" style={{ gap: spacing.xs }}>
              <Text variant="bodySmall">{t("settings.orchestratorTokens.confirm", { name: token.name, projects: confirm.projects.join(", ") })}</Text>
              <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: spacing.sm }}>
                <Button compact disabled={busy} onPress={() => setConfirm(null)}>
                  {t("common.cancel")}
                </Button>
                <Button compact disabled={busy} onPress={() => remove(token, true)} accessibilityLabel={t("settings.orchestratorTokens.confirmAction")}>
                  {t("settings.orchestratorTokens.confirmAction")}
                </Button>
              </View>
            </View>
          ) : null}
        </View>
      ))}
      <TextInput
        label={t("settings.orchestratorTokens.name")}
        accessibilityLabel={t("settings.orchestratorTokens.name")}
        value={name}
        onChangeText={setName}
        autoCapitalize="none"
        autoCorrect={false}
        disabled={busy}
      />
      <SecretInput label={t("settings.orchestratorTokens.value")} value={value} onChangeText={setValue} disabled={busy} testID="orchestrator-token-value" />
      <TextInput
        label={t("settings.orchestratorTokens.owner")}
        accessibilityLabel={t("settings.orchestratorTokens.owner")}
        value={owner}
        onChangeText={setOwner}
        autoCapitalize="none"
        autoCorrect={false}
        disabled={busy}
      />
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <Button compact disabled={busy || name.trim() === "" || value.trim() === ""} onPress={add} accessibilityLabel={t("settings.orchestratorTokens.add")}>
          {t("settings.orchestratorTokens.add")}
        </Button>
      </View>
      {loadFailure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("settings.loadFailed", { reason: t(loadFailure) })}
        </Text>
      ) : null}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t(failure)}
        </Text>
      ) : null}
    </SettingsCard>
  );
}
