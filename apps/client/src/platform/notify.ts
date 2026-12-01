// Browser notifications (#2061 T058), guarded: without the Notification API nothing is shown and
// the permission reads "unsupported".

export type NotifyPermission = "default" | "granted" | "denied" | "unsupported";

const api = (): typeof Notification | undefined => (typeof Notification === "undefined" ? undefined : Notification);

export function notifyPermission(): NotifyPermission {
  return api()?.permission ?? "unsupported";
}

/** Asks the user once; resolves with the answer. */
export async function requestNotifyPermission(): Promise<NotifyPermission> {
  const n = api();
  if (!n) return "unsupported";
  try {
    return await n.requestPermission();
  } catch {
    return n.permission;
  }
}

/** Shows a notification when allowed; `onClick` runs when the user clicks it. */
export function showNotification(title: string, body: string, onClick?: () => void): void {
  const n = api();
  if (n?.permission !== "granted") return;
  try {
    const shown = new n(title, { body });
    if (onClick) {
      shown.onclick = () => {
        globalThis.focus?.();
        onClick();
      };
    }
  } catch {
    // Some browsers allow notifications only from a service worker: show nothing.
  }
}

/** Whether the page is hidden (another tab, a minimised window). */
export const pageHidden = (): boolean => typeof document !== "undefined" && document.visibilityState === "hidden";
