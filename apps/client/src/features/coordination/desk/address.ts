// The desk's addresses (#2989, contracts/desk-ui.md): `/coordinator?id=<id>` names the coordinator, so a
// reload, a saved address and a notification's press land on it.
import { windowChoice } from "./selection";

export interface DeskHref {
  pathname: string;
  params: Record<string, string>;
}

/** The desk on coordinator `id`. */
export const deskHref = (id: string): DeskHref => ({ pathname: "/coordinator", params: { id } });

/** The desk on this window's coordinator; the main address when none is remembered. */
export function windowDesk(): DeskHref {
  const id = windowChoice();
  return id === undefined ? { pathname: "/", params: {} } : deskHref(id);
}

/** Opens the desk on coordinator `id`. The router is loaded on use, so a view renders without it (component tests). */
export function openCoordinator(id: string): void {
  void import("expo-router").then(({ router }) => router.push(deskHref(id) as never));
}
