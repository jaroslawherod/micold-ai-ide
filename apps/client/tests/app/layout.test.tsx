import React from "react";
import { AccessibilityInfo } from "react-native";
import { act, render, screen } from "@testing-library/react-native";

// The slot shows which scheme the root layout gave the theme.
jest.mock("expo-router", () => {
  const { Text } = require("react-native");
  const { useTheme } = require("react-native-paper");
  return {
    Slot: () => <Text testID="slot">{useTheme().dark ? "dark" : "light"}</Text>,
    Redirect: () => null,
    usePathname: () => "/sign-in",
    useRouter: () => ({ replace: jest.fn(), push: jest.fn() }),
    useGlobalSearchParams: () => ({}),
  };
});

let mockSystemScheme: "light" | "dark" = "light";
jest.mock("../../src/theme/useColorScheme", () => ({ useColorScheme: () => mockSystemScheme }));

import RootLayout from "../../app/_layout";
import { preferences } from "../../src/platform/preferences";
import Index from "../../app/(app)/sessions";
import ProtectedLayout from "../../app/(app)/_layout";
import { IntlProvider } from "../../src/i18n/IntlProvider";
import { renderWithApi } from "../support/renderWithApi";

describe("root layout and index", () => {
  const mode = process.env.EXPO_PUBLIC_API_MODE;
  afterEach(() => {
    process.env.EXPO_PUBLIC_API_MODE = mode;
  });

  it("renders the routed slot inside the providers", async () => {
    process.env.EXPO_PUBLIC_API_MODE = "mock";
    await render(<RootLayout />);
    expect(screen.getByTestId("slot")).toBeTruthy();
  });

  const dirAbove = () => {
    type Node = { props: { dir?: string }; parent: Node | null };
    for (let n = screen.getByTestId("slot") as unknown as Node | null; n; n = n.parent) if (n.props.dir) return n.props.dir;
    return undefined;
  };

  it("sets no direction on the tree under an LTR page", async () => {
    process.env.EXPO_PUBLIC_API_MODE = "mock";
    await render(<RootLayout />);
    expect(dirAbove()).toBeUndefined();
  });

  it("hands dir=rtl to the tree under an RTL page, so start/end styles mirror", async () => {
    process.env.EXPO_PUBLIC_API_MODE = "mock";
    // This project renders native components with no DOM: stand in a document whose root is dir=rtl.
    const g = globalThis as { document?: unknown };
    const saved = g.document;
    g.document = { documentElement: { getAttribute: (name: string) => (name === "dir" ? "rtl" : null) } };
    try {
      await render(<RootLayout />);
      expect(dirAbove()).toBe("rtl");
    } finally {
      g.document = saved;
    }
  });

  it("wraps the protected group's routes in the auth gate", async () => {
    process.env.EXPO_PUBLIC_API_MODE = "mock";
    const { ApiProvider } = require("../../src/platform/api/ApiProvider");
    const { SessionProvider } = require("../../src/features/access/SessionProvider");
    await render(
      <IntlProvider>
        <ApiProvider>
          <SessionProvider>
            <ProtectedLayout />
          </SessionProvider>
        </ApiProvider>
      </IntlProvider>,
    );
    expect(screen.getByTestId("slot")).toBeTruthy();
  });

  it("explains, instead of crashing, when the orchestrator client cannot be created", async () => {
    process.env.EXPO_PUBLIC_API_MODE = "real";
    jest.spyOn(require("../../src/platform/api/select"), "selectApi").mockImplementation(() => {
      throw new Error("no client");
    });
    await render(<RootLayout />);
    expect(screen.queryByTestId("slot")).toBeNull();
    expect(screen.getByRole("alert")).toHaveTextContent(/The orchestrator connection is not available in this build\./); // the banner's icon glyph precedes it
  });

  it("shows the title from the catalog and no language picker (2174 FR-014)", async () => {
    // A pulsing indicator never settles `act`; reduced motion keeps the test to one frame.
    jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
    await renderWithApi(<Index />).view;
    await act(async () => {});
    expect(screen.getByRole("link", { name: "Micold home" })).toBeTruthy();
    expect(screen.queryByRole("radiogroup")).toBeNull();
  });

  // 2174 T065 (FR-016, US4 scenario 4): the scheme is the theme preference, or the system's for System.
  describe("colour scheme", () => {
    beforeEach(() => {
      jest.restoreAllMocks();
      process.env.EXPO_PUBLIC_API_MODE = "mock";
      mockSystemScheme = "light";
    });
    afterEach(() => preferences.getState().setTheme("system"));

    it.each([
      ["light", "dark", "light"],
      ["dark", "light", "dark"],
      ["system", "dark", "dark"],
      ["system", "light", "light"],
    ] as const)("theme %s with the system %s renders %s", async (theme, system, shown) => {
      preferences.getState().setTheme(theme);
      mockSystemScheme = system;
      await render(<RootLayout />);
      expect(screen.getByTestId("slot")).toHaveTextContent(shown);
    });

    it("applies a changed choice at once", async () => {
      await render(<RootLayout />);
      expect(screen.getByTestId("slot")).toHaveTextContent("light");
      await act(async () => preferences.getState().setTheme("dark"));
      expect(screen.getByTestId("slot")).toHaveTextContent("dark");
    });
  });
});
