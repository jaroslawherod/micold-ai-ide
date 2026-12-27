// A project's MCP servers (#2277 US5, FR-019 to FR-024): each one is an #2175 upstream credential
// mapped to the project, so a session reaches it through the credential relay and never holds its
// token. A token goes one way: its field is cleared once saved, and the list shows only that one is
// saved. Adding a server stores the credential, then maps it; a refused map removes it again, so
// nothing is left stored. An existing credential can be picked instead of entering a token again.
// Removing a server unmaps it, and removes its credential (and value) when no other project uses it.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput } from "react-native-paper";
import type { RegistryProjectEntry, UpstreamEntry } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { SecretInput } from "../../ui/SecretInput";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { errorKeyOf } from "../../platform/api/errors";

const row = { flexDirection: "row", alignItems: "center", flexWrap: "wrap", gap: spacing.sm } as const;

export function ProjectMcpGroup({ project: p }: { project: RegistryProjectEntry }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run } = useRequest();
  const [upstreams, setUpstreams] = useState<UpstreamEntry[] | undefined>();
  const [loadFailure, setLoadFailure] = useState<MessageId | null>(null);
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [token, setToken] = useState("");
  const [replacing, setReplacing] = useState<string | null>(null);
  const [newToken, setNewToken] = useState("");
  const [done, setDone] = useState(false);
  useEffect(() => {
    let current = true;
    orchestrator.listUpstreamCredentials().then(
      (list) => current && setUpstreams(list),
      (err: unknown) => current && setLoadFailure(errorKeyOf(err)),
    );
    return () => {
      current = false;
    };
  }, [orchestrator]);
  const all = upstreams ?? [];
  const mine = all.filter((u) => u.mappedProjects.includes(p.identity));
  const others = all.filter((u) => !u.mappedProjects.includes(p.identity));
  // A mapping replaces the project's whole list: build it from a fresh read, so a server mapped
  // elsewhere since this card loaded is kept.
  const mappedNow = async () => (await orchestrator.listUpstreamCredentials()).filter((u) => u.mappedProjects.includes(p.identity)).map((u) => u.name);
  const apply = (list: UpstreamEntry[]) => {
    setUpstreams(list);
    setDone(true);
  };
  const start = (request: () => Promise<UpstreamEntry[]>, after?: () => void) => {
    setDone(false);
    run(request, (list) => {
      apply(list);
      after?.();
    });
  };
  const add = () => {
    const server = name.trim();
    start(
      async () => {
        await orchestrator.addUpstreamCredential({ name: server, url: url.trim(), auth: { header: "Authorization", scheme: "Bearer" }, value: token });
        try {
          return await orchestrator.mapProjectUpstreams(p.identity, [...(await mappedNow()), server]);
        } catch (err) {
          // Nothing stays stored when the server cannot be mapped (US5 scenario 4).
          await orchestrator.removeUpstreamCredential(server).catch(() => undefined);
          throw err;
        }
      },
      () => {
        setName("");
        setUrl("");
        setToken("");
      },
    );
  };
  const pick = (entry: UpstreamEntry) => start(async () => orchestrator.mapProjectUpstreams(p.identity, [...(await mappedNow()), entry.name]));
  const replace = (entry: UpstreamEntry) =>
    start(
      () => orchestrator.replaceUpstreamCredential(entry.name, { value: newToken }),
      () => {
        setReplacing(null);
        setNewToken("");
      },
    );
  const remove = (entry: UpstreamEntry) =>
    start(async () => {
      const list = await orchestrator.mapProjectUpstreams(
        p.identity,
        (await mappedNow()).filter((n) => n !== entry.name),
      );
      // The unmap is done: show it even if the removal below is refused.
      setUpstreams(list);
      // No other project uses it: its credential and value go too (FR-022).
      const left = list.find((u) => u.name === entry.name);
      return left && left.mappedProjects.length === 0 ? orchestrator.removeUpstreamCredential(entry.name) : list;
    });
  const ready = upstreams !== undefined && loadFailure === null;
  const reason = failure === "error.upstreamNameTaken" ? t("settings.project.mcp.nameTaken") : failure ? t(failure) : "";
  return (
    <View style={{ gap: spacing.sm }}>
      {upstreams && mine.length === 0 ? <Text variant="bodySmall">{t("settings.project.mcp.empty")}</Text> : null}
      {mine.map((entry) => (
        <View key={entry.name} testID={`project-mcp-${p.identity}-${entry.name}`} style={{ gap: spacing.xs }}>
          <View style={row}>
            <Text variant="bodyMedium" style={{ flex: 1 }}>
              {`${entry.name} · ${entry.url} · ${t(entry.saved ? "settings.project.mcp.tokenSaved" : "settings.orchestratorTokens.missing")}`}
            </Text>
            {entry.mappedProjects.length > 1 ? (
              <Text variant="labelSmall" style={{ flexBasis: "100%" }}>
                {t("settings.project.mcp.shared", { projects: entry.mappedProjects.filter((m) => m !== p.identity).join(", ") })}
              </Text>
            ) : null}
            <Button
              compact
              disabled={busy}
              onPress={() => {
                setReplacing(entry.name);
                setNewToken("");
              }}
              accessibilityLabel={t("settings.project.mcp.replace", { name: entry.name, project: p.name })}
            >
              {t("settings.orchestratorTokens.replaceAction")}
            </Button>
            <Button compact disabled={busy} onPress={() => remove(entry)} accessibilityLabel={t("settings.project.mcp.remove", { name: entry.name, project: p.name })}>
              {t("common.remove")}
            </Button>
          </View>
          {replacing === entry.name ? (
            <View style={{ gap: spacing.xs }}>
              <SecretInput label={t("settings.project.mcp.newToken", { name: entry.name })} value={newToken} onChangeText={setNewToken} disabled={busy} />
              <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: spacing.sm }}>
                <Button compact disabled={busy} onPress={() => setReplacing(null)}>
                  {t("common.cancel")}
                </Button>
                <Button compact disabled={busy || newToken.trim() === ""} onPress={() => replace(entry)} accessibilityLabel={t("settings.project.mcp.saveToken", { name: entry.name })}>
                  {t("settings.save")}
                </Button>
              </View>
            </View>
          ) : null}
        </View>
      ))}
      {others.length > 0 ? (
        <View style={{ gap: spacing.xs }}>
          <Text variant="bodySmall">{t("settings.project.mcp.pick")}</Text>
          <View style={row}>
            {others.map((entry) => (
              <Button key={entry.name} compact mode="outlined" disabled={busy || !ready} onPress={() => pick(entry)} accessibilityLabel={t("settings.project.mcp.use", { name: entry.name, project: p.name })}>
                {entry.name}
              </Button>
            ))}
          </View>
        </View>
      ) : null}
      <TextInput dense label={t("settings.project.mcp.name", { project: p.name })} accessibilityLabel={t("settings.project.mcp.name", { project: p.name })} value={name} onChangeText={setName} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <TextInput dense label={t("settings.project.mcp.url", { project: p.name })} accessibilityLabel={t("settings.project.mcp.url", { project: p.name })} value={url} onChangeText={setUrl} autoCapitalize="none" autoCorrect={false} disabled={busy} />
      <SecretInput label={t("settings.project.mcp.token", { project: p.name })} value={token} onChangeText={setToken} disabled={busy} testID={`project-mcp-token-${p.identity}`} />
      <View style={{ flexDirection: "row", justifyContent: "flex-end" }}>
        <Button compact mode="outlined" disabled={busy || !ready || name.trim() === "" || url.trim() === "" || token.trim() === ""} onPress={add} accessibilityLabel={t("settings.project.mcp.add", { project: p.name })}>
          {t("settings.project.mcp.add", { project: p.name })}
        </Button>
      </View>
      {done ? (
        <Text testID={`project-mcp-saved-${p.identity}`} variant="bodySmall">
          {t("settings.saved")}
        </Text>
      ) : null}
      {loadFailure ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t("settings.loadFailed", { reason: t(loadFailure) })}
        </Text>
      ) : null}
      {failure ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID={`project-group-mcp-failure-${p.identity}`}>
          {t("settings.saveFailed", { reason })}
        </Text>
      ) : null}
    </View>
  );
}
