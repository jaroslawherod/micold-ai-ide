// #1729 T035 (US5, FR-019..FR-022): enrollment tokens in Settings → Daemons: the secret once, the states,
// revoke, nothing for a non-Owner, the certificate state with the renewing hint, and Polish.
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { daemonId } from "@micold/protocol";
import { localeStore } from "../../../src/i18n/localeStore";
import { openSettings } from "../../support/settings";

jest.setTimeout(20_000);
const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));

const section = () => screen.getByTestId("settings-enrollment");
const closeDialog = () => press(within(screen.getByTestId("enroll-token-dialog")).getByRole("button", { name: "Close" }));
const now = () => Math.floor(Date.now() / 1000);

describe("enrollment tokens (#1729 US5)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows the token once, with the command and the configuration, and never again", async () => {
    await openSettings();
    expect(within(section()).getByText("No enrollment tokens.")).toBeTruthy();
    await press(within(section()).getByRole("button", { name: "Create token" }));
    const dialog = screen.getByTestId("enroll-token-dialog");
    expect(within(dialog).getByTestId("enroll-token-secret-value")).toHaveTextContent("mce_mock1");
    expect(within(dialog).getByTestId("enroll-token-command-value")).toHaveTextContent(/micold-daemon enroll --enroll-url https:\/\/orchestrator\.example:8443\/v1\/enroll --ca-sha256 [0-9a-f]{64} --token-file/);
    expect(within(dialog).getByTestId("enroll-token-config-value")).toHaveTextContent(/\[orchestrator\].*enroll_url = /);
    expect(within(dialog).getByText(/shown only once/)).toBeTruthy();

    await press(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByTestId("enroll-token-dialog")).toBeNull());
    expect(screen.queryByText(/mce_mock1/)).toBeNull();
    // The list has the token's row and not its secret; a second token has a secret of its own.
    expect(within(section()).getByTestId("enroll-token-tok1")).toHaveTextContent(/Pending/);
    await press(within(section()).getByRole("button", { name: "Create token" }));
    expect(screen.getByTestId("enroll-token-secret-value")).toHaveTextContent("mce_mock2");
    expect(screen.queryByText(/mce_mock1/)).toBeNull();
  });

  it("lists each state with its creator, its times and the daemon that used it", async () => {
    const mock = await openSettings();
    await press(within(section()).getByRole("button", { name: "Create token" }));
    await closeDialog();
    await press(within(section()).getByRole("button", { name: "Create token" }));
    await closeDialog();
    await act(async () => mock.control.enrollDaemon("tok1", daemonId("d9")));
    await press(within(section()).getByRole("button", { name: "Revoke token tok2" }));
    const used = await screen.findByTestId("enroll-token-tok1");
    await waitFor(() => expect(screen.getByTestId("enroll-token-tok2")).toHaveTextContent(/Revoked/));
    expect(used).toHaveTextContent(/Used/);
    expect(used).toHaveTextContent(/used by d9/);
    expect(used).toHaveTextContent(/by client:owner/);
    expect(within(used).queryByRole("button", { name: /Revoke/ })).toBeNull();
    expect(within(screen.getByTestId("enroll-token-tok2")).queryByRole("button", { name: /Revoke/ })).toBeNull();
    expect(screen.queryByText(/mce_/)).toBeNull();
  });

  it("titles the token dialog and keeps Close in its action row, outside the scrolled part (#2381 M5.7)", async () => {
    await openSettings();
    await press(within(section()).getByRole("button", { name: "Create token" }));
    const scrolled = screen.getByTestId("enroll-token-body");
    expect(within(scrolled).getByTestId("enroll-token-secret-value")).toBeTruthy();
    expect(within(scrolled).queryByRole("button", { name: "Close" })).toBeNull();
    expect(within(screen.getByTestId("enroll-token-dialog")).getByRole("header", { name: "Enrollment token created" })).toBeTruthy();
  });

  it("shows a refused revoke in words", async () => {
    const mock = await openSettings();
    await press(within(section()).getByRole("button", { name: "Create token" }));
    await closeDialog();
    // Revoked elsewhere between the list and the press.
    await act(async () => mock.api.orchestrator.revokeEnrollmentToken("tok1"));
    await press(within(section()).getByRole("button", { name: "Revoke token tok1" }));
    expect(await screen.findByText(/Only a pending token can be revoked/)).toBeTruthy();
    expect(screen.getByTestId("enroll-failure").props.accessibilityRole).toBe("alert");
  });

  it("shows no token or revoke control to a user who is not the Owner", async () => {
    const mock = createMockApi();
    mock.control.setOwner(false);
    await openSettings(mock);
    expect(screen.queryByTestId("settings-enrollment")).toBeNull();
    expect(screen.queryByRole("button", { name: "Create token" })).toBeNull();
    expect(screen.queryByRole("button", { name: /^Revoke / })).toBeNull();
    expect(screen.getByTestId("daemon-row-d1")).toBeTruthy();
    await expect(mock.api.orchestrator.createEnrollmentToken()).rejects.toMatchObject({ code: "forbidden" });
  });

  it("names each daemon's certificate state, with a renewing hint near the expiry", async () => {
    const mock = createMockApi();
    mock.control.setDaemonCert(daemonId("d1"), { state: "valid", expiresAt: now() + 3600 });
    mock.control.setDaemonCert(daemonId("d2"), { state: "valid", expiresAt: now() + 20 * 3600 });
    await openSettings(mock);
    expect(screen.getByTestId("daemon-cert-d1")).toHaveTextContent(/Certificate valid until .* · renewing/);
    expect(screen.getByTestId("daemon-cert-d2")).toHaveTextContent(/Certificate valid until/);
    expect(screen.getByTestId("daemon-cert-d2")).not.toHaveTextContent("renewing");
  });

  it("shows expired and revoked certificates, and revokes a daemon after asking", async () => {
    const mock = createMockApi();
    mock.control.setDaemonCert(daemonId("d1"), { state: "expired", expiresAt: now() - 60 });
    await openSettings(mock);
    expect(screen.getByTestId("daemon-cert-d1")).toHaveTextContent("Certificate expired");
    const row = screen.getByTestId("daemon-row-d2");
    await press(within(row).getByRole("button", { name: "Revoke build-box" }));
    expect(within(row).getByText(/Revoke build-box\?/)).toBeTruthy();
    await press(within(row).getByRole("button", { name: "Revoke daemon" }));
    await waitFor(() => expect(screen.getByTestId("daemon-cert-d2")).toHaveTextContent("Certificate revoked"));
    expect(within(screen.getByTestId("daemon-row-d2")).queryByRole("button", { name: "Revoke build-box" })).toBeNull();
    expect(screen.getByTestId("daemon-status-d2")).toHaveTextContent("Offline");
  });

  it("does not revoke when cancelled", async () => {
    await openSettings();
    const row = screen.getByTestId("daemon-row-d2");
    await press(within(row).getByRole("button", { name: "Revoke build-box" }));
    await press(within(row).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByTestId("daemon-revoke-confirm-d2")).toBeNull();
    expect(screen.getByTestId("daemon-cert-d2")).toHaveTextContent(/Certificate valid/);
  });

  it("is in Polish when the locale is Polish", async () => {
    localeStore.getState().setLocale("pl");
    await openSettings();
    expect(within(section()).getByText("Tokeny rejestracji")).toBeTruthy();
    expect(within(section()).getByText("Brak tokenów rejestracji.")).toBeTruthy();
    await press(within(section()).getByRole("button", { name: "Utwórz token" }));
    const dialog = screen.getByTestId("enroll-token-dialog");
    expect(within(dialog).getByText("Token rejestracji utworzony")).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "Kopiuj Token" })).toBeTruthy();
    expect(screen.getByTestId("daemon-cert-d1")).toHaveTextContent(/Certyfikat ważny do/);
  });
});
