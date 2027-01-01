import { buildTheme } from "../../src/theme/buildTheme";
import { fontAssets, fontFamilies, iconFamily, monoFamily, sansFallbackStack, sansFamily, sansFamilyForWeight, loadTerminalFont, terminalFontStack } from "../../src/platform/fonts";

describe("fonts", () => {
  it("leads the terminal's font stack with the bundled monospace face (#3128)", () => {
    const [first, ...rest] = terminalFontStack.split(",").map((f) => f.trim().replace(/^'|'$/g, ""));
    expect(first).toBe(monoFamily);
    expect(fontFamilies).toContain(first);
    expect(rest).toEqual(["monospace"]);
  });

  it("waits for the terminal's face, and resolves when it fails to load (#3128)", async () => {
    const load = jest.fn(() => Promise.reject(new Error("offline")));
    Object.defineProperty(document, "fonts", { value: { load }, configurable: true });
    await expect(loadTerminalFont()).resolves.toBeUndefined();
    expect(load).toHaveBeenCalledWith(`1em ${monoFamily}`);
    Reflect.deleteProperty(document, "fonts");
  });

  it("registers Inter for text and Fira Mono for code", () => {
    expect(sansFamily).toMatch(/Inter/);
    expect(monoFamily).toMatch(/Fira ?Mono/i);
    expect(fontFamilies).toEqual(expect.arrayContaining([sansFamily, monoFamily]));
  });

  it("bundles a font file for every registered weight, none fetched from a URL", () => {
    const names = Object.keys(fontAssets);
    expect(names.some((n) => n.startsWith("Inter"))).toBe(true);
    expect(names.some((n) => n.startsWith("FiraMono"))).toBe(true);
    for (const asset of Object.values(fontAssets)) {
      expect(typeof asset === "string" ? asset : "asset").not.toMatch(/^https?:/);
    }
  });

  it("bundles the MaterialCommunityIcons font for Paper's icons, not fetched from a URL (2174 T048)", () => {
    // The family name `@expo/vector-icons`' MaterialCommunityIcons set renders with.
    expect(iconFamily).toBe("material-community");
    const asset = (fontAssets as Record<string, unknown>)[iconFamily];
    expect(asset).toBeDefined();
    expect(typeof asset === "string" ? asset : "asset").not.toMatch(/^https?:/);
  });

  it("puts the sans family on every Paper type role", () => {
    const theme = buildTheme("light");
    expect(theme.fonts.bodyMedium.fontFamily).toBe(sansFamily);
    expect(theme.fonts.titleLarge.fontFamily).toMatch(/^Inter/);
  });

  it("bundles Inter 400, 500 and 600 and keeps a system fallback (#2381 FR-005)", () => {
    expect(sansFamilyForWeight(400)).toBe("Inter_400Regular");
    expect(sansFamilyForWeight(500)).toBe("Inter_500Medium");
    expect(sansFamilyForWeight(600)).toBe("Inter_600SemiBold");
    for (const family of [400, 500, 600].map(sansFamilyForWeight)) expect(fontFamilies).toContain(family);
    expect(sansFallbackStack).toMatch(/system-ui/);
  });
});
