// 2174 T023 (FR-028): the platform's modifier key, read once from the browser: Cmd on macOS, else Ctrl.

type Nav = { platform?: string; userAgentData?: { platform?: string } };

/** Loads a fresh copy of the module with `navigator` reading as `nav`. */
function load(nav: Nav) {
  const platform = jest.spyOn(window.navigator, "platform", "get").mockReturnValue(nav.platform ?? "");
  Object.defineProperty(window.navigator, "userAgentData", { value: nav.userAgentData, configurable: true });
  let mod!: typeof import("../../src/platform/keyboard");
  jest.isolateModules(() => {
    mod = require("../../src/platform/keyboard");
  });
  return { mod, platform };
}

describe("keyboard platform", () => {
  afterEach(() => {
    jest.restoreAllMocks();
    Object.defineProperty(window.navigator, "userAgentData", { value: undefined, configurable: true });
  });

  it("is macOS from userAgentData.platform, and labels the modifier Cmd", () => {
    const { mod } = load({ platform: "Win32", userAgentData: { platform: "macOS" } });
    expect(mod.isMac()).toBe(true);
    expect(mod.modKeyLabel()).toBe("Cmd");
  });

  it("falls back to navigator.platform", () => {
    expect(load({ platform: "MacIntel" }).mod.isMac()).toBe(true);
    expect(load({ platform: "Linux x86_64" }).mod.isMac()).toBe(false);
  });

  it("labels the modifier Ctrl elsewhere", () => {
    const { mod } = load({ platform: "Win32", userAgentData: { platform: "Windows" } });
    expect(mod.isMac()).toBe(false);
    expect(mod.modKeyLabel()).toBe("Ctrl");
  });

  it("reads the platform once", () => {
    const { mod, platform } = load({ platform: "MacIntel" });
    mod.isMac();
    mod.isMac();
    mod.modKeyLabel();
    expect(platform.mock.calls.length).toBeLessThanOrEqual(1);
  });
});
