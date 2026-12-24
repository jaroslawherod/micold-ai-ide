// Sign-in (US1, FR-007; #1733 M3, FR-022): only the providers the auth service reports as configured,
// a "not set up" state when there are none, a translated message for each refusal with a retry, a
// return to the route the person asked for, and the second half of a provider sign-in (the provider
// sends the person back here with `?auth_code=`; an invite arrives as `?invite=`). All text comes
// from the catalog. One card, centred, at most 400 px wide,
// with no language picker: the page follows the browser's language until one is chosen in Settings
// (2174 FR-008, FR-014).
import React, { useCallback, useEffect, useRef, useState } from "react";
import { ScrollView, View } from "react-native";
import { ActivityIndicator, Button, Card, Text, useTheme } from "react-native-paper";
import { useLocalSearchParams, useRouter } from "expo-router";
import { isAuthFailure, type AuthFailureReason, type AuthProvider } from "@micold/protocol";
import { useApi } from "../src/platform/api/ApiProvider";
import { returnTarget } from "../src/features/access/guard";
import { useSession } from "../src/features/access/SessionProvider";
import { useT } from "../src/i18n/IntlProvider";
import { useTitle } from "../src/i18n/useTitle";
import { spacing } from "../src/theme/tokens.generated";

type Providers = AuthProvider[] | "loading" | "failed";
/** `provider` is absent for a return that no sign-in of this tab started. */
type Failure = { reason: AuthFailureReason | "error"; provider?: { id: string; name: string } } | null;

/** The card's widest, in px (FR-008). */
const CARD_MAX_WIDTH = 400;

const FAILURE_MESSAGE = {
  refused: "signin.refused",
  cancelled: "signin.cancelled",
  failed: "signin.failed",
  error: "signin.failed",
  uninvited: "signin.uninvited",
  invalidInvite: "signin.invalidInvite",
  rateLimited: "signin.rateLimited",
  expired: "signin.expired",
  removed: "signin.removed",
  noLink: "signin.localNoLink",
  linkUsed: "signin.localLinkUsed",
} as const;

export default function SignIn() {
  const t = useT();
  const theme = useTheme();
  const { auth } = useApi();
  const router = useRouter();
  const { returnTo, invite } = useLocalSearchParams<{ returnTo?: string; invite?: string }>();
  const setSession = useSession((s) => s.setSession);
  const lostNotice = useSession((s) => s.notice);
  const [providers, setProviders] = useState<Providers>("loading");
  const [failure, setFailure] = useState<Failure>(null);
  const [busy, setBusy] = useState(false);
  const [going, setGoing] = useState<string | null>(null);
  // The invite and route a returned sign-in started with: the URL no longer carries them, a retry needs them.
  const [resume, setResume] = useState<{ invite?: string; returnTo?: string }>({});
  // A provider's return is finished first, before any button shows (the real service only).
  const [completing, setCompleting] = useState(auth.completeSignIn !== undefined);
  const completed = useRef(false);
  useTitle("signin.title");

  useEffect(() => {
    if (!auth.completeSignIn || completed.current) return;
    completed.current = true;
    auth.completeSignIn().then(
      (done) => {
        if (done && !isAuthFailure(done)) {
          setSession(done.session);
          router.replace(returnTarget(done.returnTo ?? returnTo) as never);
          return;
        }
        if (done?.resume) setResume(done.resume);
        if (done) setFailure({ reason: done.failure, provider: done.providerId ? { id: done.providerId, name: done.providerName ?? done.providerId } : undefined });
        setCompleting(false);
      },
      () => {
        setFailure({ reason: "error" });
        setCompleting(false);
      },
    );
  }, [auth, router, returnTo, setSession]);

  const load = useCallback(() => {
    setProviders("loading");
    auth.listProviders().then(
      (all) => setProviders(all.filter((p) => p.configured)),
      () => setProviders("failed"),
    );
  }, [auth]);
  useEffect(load, [load]);

  const signIn = async (provider: { id: string; name: string }) => {
    setBusy(true);
    setGoing(provider.name);
    setFailure(null);
    let result: Awaited<ReturnType<typeof auth.signIn>>;
    try {
      result = await auth.signIn(provider.id, { invite: resume.invite ?? invite, returnTo: resume.returnTo ?? returnTo });
    } catch {
      setFailure({ reason: "error", provider });
      return;
    } finally {
      setBusy(false);
      setGoing(null);
    }
    if (isAuthFailure(result)) {
      setFailure({ reason: result.failure, provider });
      return;
    }
    setSession(result);
    router.replace(returnTarget(resume.returnTo ?? returnTo) as never);
  };

  return (
    <ScrollView
      style={{ flex: 1, backgroundColor: theme.colors.background }}
      contentContainerStyle={{ flexGrow: 1, justifyContent: "center", padding: spacing.md }}
    >
      <View testID="sign-in-card" style={{ width: "100%", maxWidth: CARD_MAX_WIDTH, alignSelf: "center" }}>
        <Card mode="elevated">
          <Card.Content style={{ gap: spacing.md, paddingVertical: spacing.lg }}>
            <Text variant="headlineSmall" accessibilityRole="header">
              {t("signin.title")}
            </Text>
            {completing && (
              <>
                <ActivityIndicator accessibilityLabel={t("signin.completing")} />
                <Text>{t("signin.completing")}</Text>
              </>
            )}
            {!completing && lostNotice && !failure && <Text accessibilityRole="alert">{t("signin.expired")}</Text>}
            {!completing && providers === "loading" && <ActivityIndicator accessibilityLabel={t("signin.loading")} />}
            {!completing && providers === "failed" && (
              <>
                <Text accessibilityRole="alert">{t("signin.loadFailed")}</Text>
                <Button mode="outlined" onPress={load} accessibilityLabel={t("signin.retry")}>
                  {t("signin.retry")}
                </Button>
              </>
            )}
            {!completing && Array.isArray(providers) && providers.length === 0 && <Text>{t("signin.notSetUp")}</Text>}
            {!completing &&
              Array.isArray(providers) &&
              providers.map((p) => (
                <Button
                  key={p.id}
                  mode="contained"
                  disabled={busy}
                  onPress={() => void signIn(p)}
                  accessibilityLabel={t("signin.with", { provider: p.name })}
                >
                  {t("signin.with", { provider: p.name })}
                </Button>
              ))}
            {going !== null && <Text>{t("signin.redirecting", { provider: going })}</Text>}
            {!completing && failure && (
              <View style={{ gap: spacing.sm }}>
                <Text accessibilityRole="alert" style={{ color: theme.colors.error }}>
                  {t(FAILURE_MESSAGE[failure.reason], { provider: failure.provider?.name ?? "" })}
                </Text>
                <Button mode="outlined" onPress={() => (failure.provider ? void signIn(failure.provider) : load())} accessibilityLabel={t("signin.retry")}>
                  {t("signin.retry")}
                </Button>
              </View>
            )}
          </Card.Content>
        </Card>
      </View>
    </ScrollView>
  );
}
