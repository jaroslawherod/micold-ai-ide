import { buildTheme } from "../../src/theme/buildTheme";

// WCAG 2.x relative luminance and contrast ratio of two #rrggbb colours.
function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
}
function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi! + 0.05) / (lo! + 0.05);
}

// The text/surface pairs SettingsCard and SectionIndex draw with (#2277, FR-011).
describe.each(["light", "dark"] as const)(
  "Settings card colours, %s scheme",
  (scheme) => {
    const c = buildTheme(scheme).colors;
    it.each([
      ["card title on section card", c.onSurface, c.elevation.level1],
      [
        "card description on section card",
        c.onSurfaceVariant,
        c.elevation.level1,
      ],
      ["card text on nested card", c.onSurface, c.surface],
      ["index entry", c.onSurfaceVariant, c.surface],
      ["current index entry", c.onSecondaryContainer, c.secondaryContainer],
    ])("%s reaches 4.5:1", (_, fg, bg) => {
      expect(contrast(fg as string, bg as string)).toBeGreaterThanOrEqual(4.5);
    });
  },
);
