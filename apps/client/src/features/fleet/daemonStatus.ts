// A daemon's status in words, one label wherever it shows: the sidebar's daemon row and the
// settings' daemon list (#2168).
import { assertNever, type DaemonStatus } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";

export function statusLabel(status: DaemonStatus): MessageId {
  switch (status) {
    case "online":
      return "daemon.status.online";
    case "offline":
      return "daemon.status.offline";
    case "needs-update":
      return "daemon.status.needsUpdate";
    default:
      return assertNever(status);
  }
}
