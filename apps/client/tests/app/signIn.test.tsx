import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { localeStore } from "../../src/i18n/localeStore";
import { colors, shape } from "../../src/theme/tokens.generated";
import { renderWithApi, sessionProbe } from "../support/renderWithApi";

const mockReplace = jest.fn();
const mockParams: { returnTo?: string; invite?: string } = {};
jest.mock("expo-router", () => ({
  useRouter: () => ({ replace: mockReplace }),
  useLocalSearchParams: () => mockParams,
}));

import SignIn from "../../app/sign-in";

async function show(mock = createMockApi()) {
  const { view } = renderWithApi(<SignIn />, mock);
  await view;
  await act(async () => undefined);
  return mock;
}

describe("sign-in page", () => {
  beforeEach(() => {
    mockReplace.mockClear();
    delete mockParams.returnTo;
    delete mockParams.invite;
    localeStore.getState().setLocale("en");
  });

  it("lists exactly the configured providers, named by the provider", async () => {
    await show();
    expect(screen.getAllByRole("button").map((b) => b.props.accessibilityLabel)).toEqual(["Sign in with GitHub", "Sign in with Google"]);
    expect(screen.queryByText(/GitLab/)).toBeNull();
    expect(screen.getByRole("header", { name: "Sign in to Micold" })).toBeTruthy();
  });

  it("shows that sign-in is not set up when no provider is configured", async () => {
    const mock = createMockApi();
    mock.control.setProviders([{ id: "gitlab", name: "GitLab", configured: false }]);
    await show(mock);
    expect(screen.getByText(/Sign-in is not set up/)).toBeTruthy();
    expect(screen.queryAllByRole("button")).toEqual([]);
  });

  it("signs in and returns to the asked-for route", async () => {
    mockParams.returnTo = "/sessions/s1";
    await show();
    await fireEvent.press(screen.getByRole("button", { name: "Sign in with GitHub" }));
    expect(sessionProbe.signedIn).toBe(true);
    expect(mockReplace).toHaveBeenCalledWith("/sessions/s1");
  });

  it("goes home when no route was asked for", async () => {
    await show();
    await fireEvent.press(screen.getByRole("button", { name: "Sign in with Google" }));
    expect(mockReplace).toHaveBeenCalledWith("/");
  });

  it("shows a refusal with a retry, and no session", async () => {
    const mock = createMockApi();
    mock.control.setSignInOutcome("refused");
    await show(mock);
    await fireEvent.press(screen.getByRole("button", { name: "Sign in with GitHub" }));
    expect(screen.getByText("GitHub refused the sign-in. No session was started.")).toBeTruthy();
    expect(sessionProbe.signedIn).toBe(false);
    mock.control.setSignInOutcome("signedIn");
    await fireEvent.press(screen.getByRole("button", { name: "Try again" }));
    expect(sessionProbe.signedIn).toBe(true);
  });

  it.each([
    ["noLink", "No sign-in link. Open the sign-in link that `mise run local-stack` printed, or run `mise run local-stack-link` for a new one."],
    ["linkUsed", "That sign-in link was already used or has expired. Run `mise run local-stack-link` for a new one and open it."],
  ] as const)("tells the local sign-in's %s refusal what to do (#2270)", async (outcome, message) => {
    const mock = createMockApi();
    mock.control.setSignInOutcome(outcome);
    await show(mock);
    await fireEvent.press(screen.getByRole("button", { name: "Sign in with GitHub" }));
    expect(screen.getByText(message)).toBeTruthy();
    expect(screen.queryByText(/refused the sign-in/)).toBeNull();
    expect(sessionProbe.signedIn).toBe(false);
  });

  it("shows a cancellation", async () => {
    const mock = createMockApi();
    mock.control.setSignInOutcome("cancelled");
    await show(mock);
    await fireEvent.press(screen.getByRole("button", { name: "Sign in with Google" }));
    expect(screen.getByText("The sign-in with Google was cancelled.")).toBeTruthy();
    expect(mockReplace).not.toHaveBeenCalled();
  });

  it("offers a retry when the providers cannot be loaded", async () => {
    const mock = createMockApi();
    const list = jest.spyOn(mock.api.auth, "listProviders").mockRejectedValueOnce(new Error("down"));
    await show(mock);
    expect(screen.getByText("The sign-in options could not be loaded.")).toBeTruthy();
    await fireEvent.press(screen.getByRole("button", { name: "Try again" }));
    await act(async () => undefined);
    expect(list).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("button", { name: "Sign in with GitHub" })).toBeTruthy();
  });

  it("shows an error with a retry when the sign-in call itself fails", async () => {
    const mock = createMockApi();
    jest.spyOn(mock.api.auth, "signIn").mockRejectedValueOnce(new Error("network"));
    await show(mock);
    await fireEvent.press(screen.getByRole("button", { name: "Sign in with GitHub" }));
    expect(screen.getByText("The sign-in with GitHub failed. Check the connection and try again.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Sign in with GitHub" })).not.toBeDisabled();
    await fireEvent.press(screen.getByRole("button", { name: "Try again" }));
    expect(sessionProbe.signedIn).toBe(true);
  });

  // 2174 T061 (FR-008, FR-014, US5 scenario 3): one card, centred, at most 400 px wide; no language picker.
  it("shows its content in one centred card at most 400 px wide", async () => {
    await show();
    const card = screen.getByTestId("sign-in-card");
    expect(card).toHaveStyle({ maxWidth: 400, width: "100%", alignSelf: "center" });
    expect(within(card).getByRole("header", { name: "Sign in to Micold" })).toBeTruthy();
    expect(within(card).getByRole("button", { name: "Sign in with GitHub" })).toBeTruthy();
  });

  // #2381 M5.7: the kit's flat card (R-CARD-1, R-ELEV-1) and one primary per view (R-BTN-1).
  it("draws the card flat, with a border and no shadow", async () => {
    await show();
    const card = within(screen.getByTestId("sign-in-card")).getByTestId("sign-in-surface");
    expect(card).toHaveStyle({ borderWidth: 1, borderRadius: shape.medium, borderColor: colors.light.outlineVariant });
    expect(card).not.toHaveStyle({ elevation: 1 });
  });

  it("makes the only provider's button primary", async () => {
    const mock = createMockApi();
    mock.control.setProviders([{ id: "github", name: "GitHub", configured: true }]);
    await show(mock);
    expect(screen.getByRole("button", { name: "Sign in with GitHub" })).toHaveStyle({ backgroundColor: colors.light.primary });
  });

  it("makes several providers' buttons all tonal, so none is favoured", async () => {
    await show();
    for (const button of screen.getAllByRole("button")) expect(button).toHaveStyle({ backgroundColor: colors.light.secondaryContainer });
  });

  it("shows a failed load and a failed sign-in as error banners holding the retry", async () => {
    const mock = createMockApi();
    mock.control.setSignInOutcome("uninvited");
    await show(mock);
    await fireEvent.press(screen.getByRole("button", { name: "Sign in with GitHub" }));
    expect(within(screen.getByTestId("sign-in-failure")).getByRole("button", { name: "Try again" })).toBeTruthy();
  });

  it("shows no language picker", async () => {
    await show();
    expect(screen.queryByRole("radiogroup")).toBeNull();
  });

  it("takes every string from the catalog (Polish)", async () => {
    localeStore.getState().setLocale("pl");
    await show();
    expect(screen.getByRole("header", { name: "Zaloguj się do Micold" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Zaloguj przez GitHub" })).toBeTruthy();
  });

  // #1733 M3 (FR-022, FR-023): every refusal reads as its own translated message, with a retry.
  describe("refusals", () => {
    const MESSAGES = {
      uninvited: ["GitHub signed you in, but this account has not been invited. Ask the owner of this Micold for an invite.", "GitHub zalogował Cię, ale to konto nie zostało zaproszone. Poproś właściciela tego Micold o zaproszenie."],
      rateLimited: ["Too many sign-in attempts. Wait a minute, then try again.", "Zbyt wiele prób logowania. Odczekaj minutę i spróbuj ponownie."],
      expired: ["The sign-in expired or was already used. Try again.", "Logowanie wygasło lub zostało już użyte. Spróbuj ponownie."],
      removed: ["This account has been removed from this Micold. Ask the owner if that is a mistake.", "To konto zostało usunięte z tego Micold. Jeśli to pomyłka, poproś właściciela."],
      invalidInvite: ["This invite is not valid for GitHub: it may be expired, already used or made for another account. Ask the owner for a new one.", "To zaproszenie nie działa dla GitHub: mogło wygasnąć, zostać już użyte lub dotyczyć innego konta. Poproś właściciela o nowe."],
    } as const;

    it.each(Object.entries(MESSAGES))("shows %s in English and Polish, with a retry and no session", async (outcome, [en, pl]) => {
      const mock = createMockApi();
      mock.control.setSignInOutcome(outcome as keyof typeof MESSAGES);
      await show(mock);
      await fireEvent.press(screen.getByRole("button", { name: "Sign in with GitHub" }));
      expect(screen.getByText(en)).toBeTruthy();
      expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
      expect(sessionProbe.signedIn).toBe(false);
      await act(async () => localeStore.getState().setLocale("pl"));
      expect(screen.getByText(pl)).toBeTruthy();
    });

    it("says the session ended when a signed-in session is lost", async () => {
      const mock = await show();
      await fireEvent.press(screen.getByRole("button", { name: "Sign in with GitHub" }));
      await act(async () => mock.control.expireSession());
      expect(screen.getByText("The sign-in expired or was already used. Try again.")).toBeTruthy();
    });
  });

  describe("the round trip through the provider", () => {
    it("hands the invite from ?invite= and the asked-for route to the sign-in", async () => {
      mockParams.invite = "inv-1";
      mockParams.returnTo = "/sessions/s1";
      const mock = createMockApi();
      const signIn = jest.spyOn(mock.api.auth, "signIn");
      await show(mock);
      await fireEvent.press(screen.getByRole("button", { name: "Sign in with GitHub" }));
      expect(signIn).toHaveBeenCalledWith("github", { invite: "inv-1", returnTo: "/sessions/s1" });
    });

    it("tells the person they are being taken to the provider, and disables the buttons meanwhile", async () => {
      const mock = createMockApi();
      jest.spyOn(mock.api.auth, "signIn").mockReturnValue(new Promise(() => undefined));
      await show(mock);
      await fireEvent.press(screen.getByRole("button", { name: "Sign in with GitHub" }));
      expect(screen.getByText("Taking you to GitHub…")).toBeTruthy();
      expect(screen.getByRole("button", { name: "Sign in with Google" })).toBeDisabled();
    });

    it("finishes a sign-in the provider sent the person back to, then opens the asked-for route", async () => {
      const mock = createMockApi();
      const session = await mock.api.auth.signIn("github");
      let finish: (v: unknown) => void = () => undefined;
      mock.api.auth.completeSignIn = () => new Promise((r) => (finish = r as never));
      await show(mock);
      expect(screen.getByText("Completing the sign-in…")).toBeTruthy();
      expect(screen.queryByRole("button", { name: "Sign in with GitHub" })).toBeNull();
      await act(async () => finish({ session, returnTo: "/sessions/s1" }));
      expect(sessionProbe.signedIn).toBe(true);
      expect(mockReplace).toHaveBeenCalledWith("/sessions/s1");
    });

    it("shows how a returned sign-in failed, and retries with the provider it was for", async () => {
      const mock = createMockApi();
      mock.api.auth.completeSignIn = async () => ({ failure: "uninvited", providerId: "github", providerName: "GitHub" });
      const signIn = jest.spyOn(mock.api.auth, "signIn");
      await show(mock);
      expect(screen.getByText(/GitHub signed you in, but this account has not been invited/)).toBeTruthy();
      await fireEvent.press(screen.getByRole("button", { name: "Try again" }));
      expect(signIn).toHaveBeenCalledWith("github", expect.anything());
    });

    it("shows nothing of the sign-in when a plain visit has nothing to finish", async () => {
      const mock = createMockApi();
      mock.api.auth.completeSignIn = async () => null;
      await show(mock);
      expect(screen.queryByText("Completing the sign-in…")).toBeNull();
      expect(screen.getByRole("button", { name: "Sign in with GitHub" })).toBeTruthy();
    });
  });
});
