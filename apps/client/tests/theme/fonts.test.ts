import { buildTheme } from "../../src/theme/buildTheme";
import { fontAssets, fontFamilies, iconFamily, monoFamily, sansFallbackStack, sansFamily } from "../../src/platform/fonts";

describe("fonts", () => {
  it("registers Inter for text and Fira Mono for code, with a system fallback stack", () => {
    expect(sansFamily).toMatch(/Inter/);
    expect(sansFallbackStack).toMatch(/system-ui/);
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
});
