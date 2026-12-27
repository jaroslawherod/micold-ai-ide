// #2206 T019 (FR-010, FR-012, FR-014): the shared mode list: its order, Bypass flagged and never the
// default, and every name and description in both languages.
import en from "../../../src/i18n/en.json";
import pl from "../../../src/i18n/pl.json";
import { DEFAULT_PERMISSION_MODE, modeChoice, PERMISSION_MODES } from "../../../src/features/sessions/permissionModes";

describe("permission modes", () => {
  it("lists Auto, Default, Accept edits, Plan, Bypass in that order", () => {
    expect(PERMISSION_MODES.map((m) => m.value)).toEqual(["auto", "default", "accept_edits", "plan", "bypass"]);
  });

  it("starts in Auto and flags only Bypass for confirmation, never as the default", () => {
    expect(DEFAULT_PERMISSION_MODE).toBe("auto");
    expect(PERMISSION_MODES.filter((m) => m.bypass).map((m) => m.value)).toEqual(["bypass"]);
    expect(modeChoice(DEFAULT_PERMISSION_MODE).bypass).toBe(false);
  });

  it("names every mode and its description in English and Polish", () => {
    for (const m of PERMISSION_MODES) {
      for (const key of [m.label, m.hint]) {
        expect((en as Record<string, string>)[key]).toBeTruthy();
        expect((pl as Record<string, string>)[key]).toBeTruthy();
      }
    }
    for (const key of ["mode.label", "mode.current", "mode.failed", "mode.autoUnavailable", "mode.bypassTitle", "mode.bypassBody", "mode.bypassConfirm", "refusal.daemonNeedsUpgrade"]) {
      expect((en as Record<string, string>)[key]).toBeTruthy();
      expect((pl as Record<string, string>)[key]).toBeTruthy();
    }
  });
});
