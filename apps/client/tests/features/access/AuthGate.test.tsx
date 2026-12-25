import React from "react";
import { seenSessions, usePickedWorktree } from "../../../src/features/platform/sidebar/sidebarState";
import { act, render, screen } from "@testing-library/react-native";
import { Text } from "react-native";
import { createMockApi } from "@micold/protocol/mock";

const mockReplace = jest.fn();
let mockPathname = "/";
jest.mock("expo-router", () => ({
  usePathname: () => mockPathname,
  Redirect: ({ href }: { href: string }) => {
    mockReplace(href);
    return null;
  },
}));

import { ApiProvider } from "../../../src/platform/api/ApiProvider";
import { AuthGate } from "../../../src/features/access/AuthGate";
import { SessionProvider, useSession } from "../../../src/features/access/SessionProvider";
import { IntlProvider } from "../../../src/i18n/IntlProvider";

let setSession: ((s: never) => void) | undefined;
function Setter() {
  setSession = useSession((s) => s.setSession) as never;
  return null;
}
function Probe() {
  const signedIn = useSession((s) => s.session !== null);
  return <Text>{signedIn ? "in" : "out"}</Text>;
}

function mount(mock = createMockApi()) {
  return {
    mock,
    view: render(
      <IntlProvider>
        <ApiProvider api={mock.api}>
          <SessionProvider>
            <Setter />
            <AuthGate>
              <Probe />
            </AuthGate>
          </SessionProvider>
        </ApiProvider>
      </IntlProvider>,
    ),
  };
}

describe("AuthGate", () => {
  beforeEach(() => mockReplace.mockClear());

  it("redirects a signed-out visitor to sign-in with the asked-for route", async () => {
    mockPathname = "/sessions/s1";
    await mount().view;
    expect(mockReplace).toHaveBeenCalledWith("/sign-in?returnTo=%2Fsessions%2Fs1");
    expect(screen.queryByText("out")).toBeNull();
  });

  it("does not redirect on the sign-in page", async () => {
    mockPathname = "/sign-in";
    await mount().view;
    expect(mockReplace).not.toHaveBeenCalled();
    expect(screen.getByText("out")).toBeTruthy();
  });

  it("returns to sign-in, keeping the open route, when the session expires mid-use", async () => {
    mockPathname = "/sessions/s2";
    const { mock, view } = mount();
    await view;
    const session = await mock.api.auth.signIn("github");
    await act(async () => setSession!(session as never));
    expect(screen.getByText("in")).toBeTruthy();
    mockReplace.mockClear();
    await act(async () => mock.control.expireSession());
    expect(screen.queryByText("in")).toBeNull();
    expect(screen.queryByText("out")).toBeNull();
    expect(mockReplace).toHaveBeenCalledWith("/sign-in?returnTo=%2Fsessions%2Fs2");
  });

  // #1733 M3 (FR-022): a reload keeps the person signed in through the refresh cookie.
  describe("restoring a session from the refresh cookie", () => {
    it("holds the route back, without redirecting, until the restore has answered, then shows it signed in", async () => {
      mockPathname = "/sessions/s1";
      const mock = createMockApi();
      const restored = await mock.api.auth.signIn("github");
      let answer: (s: typeof restored | null) => void = () => undefined;
      mock.api.auth.restoreSession = () => new Promise((r) => (answer = r as never));
      await mount(mock).view;
      expect(mockReplace).not.toHaveBeenCalled();
      expect(screen.queryByText("out")).toBeNull();
      await act(async () => answer(restored));
      expect(screen.getByText("in")).toBeTruthy();
      expect(mockReplace).not.toHaveBeenCalled();
    });

    it("sends the visitor to sign-in with the route when there is no cookie to restore", async () => {
      mockPathname = "/sessions/s1";
      const mock = createMockApi();
      mock.api.auth.restoreSession = async () => null;
      await mount(mock).view;
      await act(async () => undefined);
      expect(mockReplace).toHaveBeenCalledWith("/sign-in?returnTo=%2Fsessions%2Fs1");
    });

    it("treats a restore that throws as no session", async () => {
      mockPathname = "/";
      const mock = createMockApi();
      mock.api.auth.restoreSession = async () => {
        throw new Error("down");
      };
      await mount(mock).view;
      await act(async () => undefined);
      expect(mockReplace).toHaveBeenCalledWith("/sign-in");
    });
  });

  it("forgets the sidebar's state when the session is lost, as a sign-out does (2198 M1)", async () => {
    const { mock, view } = mount();
    await view;
    await act(async () => setSession!((await mock.api.auth.signIn("github")) as never));
    usePickedWorktree.getState().pick("l1" as never);
    seenSessions.add("s1" as never);
    await act(async () => mock.control.expireSession());
    expect(usePickedWorktree.getState().location).toBeUndefined();
    expect(seenSessions.size).toBe(0);
  });
});

describe("useSession", () => {
  it("needs a SessionProvider", async () => {
    jest.spyOn(console, "error").mockImplementation(() => undefined);
    await expect(render(<Probe />)).rejects.toThrow(/SessionProvider/);
  });
});
