/** Opens the app's address `href`. The router is loaded on use, so what links there renders without it (its component tests). */
export function openHref(href: string): void {
  void import("expo-router").then(({ router }) => router.push(href as never));
}
