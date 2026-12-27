// Settings › Projects from another page (#2816 FR-018).

/** Its address. */
export const PROJECT_SETTINGS_HREF = "/settings?section=projects";

/** Opens it. The router is loaded on use, so what links here renders without it (its component tests). */
export function openProjectSettings(): void {
  void import("expo-router").then(({ router }) => router.push(PROJECT_SETTINGS_HREF as never));
}
