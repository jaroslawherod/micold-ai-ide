// Browser preferences (2174 R7, data-model *Browser preferences*): the theme, the drawer's width and
// collapsed state, and the desk's side column (3069 FR-202), per browser, never sent anywhere. Each value is validated when read; storage
// that throws leaves the values in memory for the page's life (src/platform/storage.ts).
import { createStore } from "zustand/vanilla";
import { useStore } from "zustand";
import { browserStorage, safeRead, safeWrite, type KeyValueStorage } from "./storage";

export const THEME_KEY = "micold.theme";
export const DRAWER_WIDTH_KEY = "micold.drawer.width";
export const DRAWER_COLLAPSED_KEY = "micold.drawer.collapsed";

export const SIDE_HIDDEN_KEY = "micold.desk.sideHidden";
export const BOARD_SIDE_SHOWN_KEY = "micold.desk.boardSideShown";

export const THEMES = ["system", "light", "dark"] as const;
export type ThemePreference = (typeof THEMES)[number];

export const DRAWER_MIN_WIDTH = 240;
export const DRAWER_MAX_WIDTH = 480;
export const DRAWER_DEFAULT_WIDTH = 300;

export interface PreferencesState {
  theme: ThemePreference;
  drawerWidth: number;
  drawerCollapsed: boolean;
  /** The desk's right column is hidden beside the chat and the workers. */
  sideHidden: boolean;
  /** The column is shown on the board, which starts without it. */
  boardSideShown: boolean;
  setSideHidden(hidden: boolean): void;
  setBoardSideShown(shown: boolean): void;
  setTheme(theme: ThemePreference): void;
  setDrawerWidth(width: number): void;
  setDrawerCollapsed(collapsed: boolean): void;
}

const parseTheme = (raw: string | undefined): ThemePreference =>
  (THEMES as readonly string[]).includes(raw ?? "") ? (raw as ThemePreference) : "system";

const clampWidth = (width: number) => Math.min(DRAWER_MAX_WIDTH, Math.max(DRAWER_MIN_WIDTH, Math.round(width)));

function parseWidth(raw: string | undefined): number {
  const n = raw === undefined || raw.trim() === "" ? NaN : Number(raw);
  return Number.isFinite(n) ? clampWidth(n) : DRAWER_DEFAULT_WIDTH;
}

export function createPreferencesStore({ storage }: { storage: KeyValueStorage | undefined }) {
  return createStore<PreferencesState>((set) => ({
    theme: parseTheme(safeRead(storage, THEME_KEY)),
    drawerWidth: parseWidth(safeRead(storage, DRAWER_WIDTH_KEY)),
    drawerCollapsed: safeRead(storage, DRAWER_COLLAPSED_KEY) === "true",
    sideHidden: safeRead(storage, SIDE_HIDDEN_KEY) === "true",
    boardSideShown: safeRead(storage, BOARD_SIDE_SHOWN_KEY) === "true",
    setSideHidden: (sideHidden) => {
      set({ sideHidden });
      safeWrite(storage, SIDE_HIDDEN_KEY, String(sideHidden));
    },
    setBoardSideShown: (boardSideShown) => {
      set({ boardSideShown });
      safeWrite(storage, BOARD_SIDE_SHOWN_KEY, String(boardSideShown));
    },
    setTheme: (theme) => {
      if (!(THEMES as readonly string[]).includes(theme)) return;
      set({ theme });
      safeWrite(storage, THEME_KEY, theme);
    },
    setDrawerWidth: (width) => {
      if (!Number.isFinite(width)) return;
      const drawerWidth = clampWidth(width);
      set({ drawerWidth });
      safeWrite(storage, DRAWER_WIDTH_KEY, String(drawerWidth));
    },
    setDrawerCollapsed: (drawerCollapsed) => {
      set({ drawerCollapsed });
      safeWrite(storage, DRAWER_COLLAPSED_KEY, String(drawerCollapsed));
    },
  }));
}

export const preferences = createPreferencesStore({ storage: browserStorage() });

export function usePreferences<T>(select: (state: PreferencesState) => T): T {
  return useStore(preferences, select);
}
