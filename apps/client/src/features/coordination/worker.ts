// A worker's pod in words (#2915, contracts/agent-tools.md *Cause keys*): the server's `worker.pod.not_online`
// is `coordinator.worker.cause.notOnline`.
import type { LastSizeView, PodSize, TaskRow, WorkerPodState, WorkerPodView } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";
import type { Translator } from "../../i18n/translator";
import { sizeText } from "./workerTuning";

/** Its next pod asks for more than the last one, which the cluster has no room for (#2996 FR-030): it is not unreachable. */
const WAITS_FOR_ROOM = "worker.pod.waiting_for_room";

/** Its new pod is up, and its session could not be started in it (#3080). */
const NOT_RESUMED = "worker.pod.not_resumed";

const CAUSES: Readonly<Record<string, MessageId>> = {
  "worker.pod.not_online": "coordinator.worker.cause.notOnline",
  "worker.pod.failed": "coordinator.worker.cause.failed",
  "worker.pod.image": "coordinator.worker.cause.image",
  "worker.pod.storage": "coordinator.worker.cause.storage",
  "worker.pod.clone_broken_off": "coordinator.worker.cause.cloneBrokenOff",
  "worker.pod.clone_timeout": "coordinator.worker.cause.cloneTimeout",
  "worker.pod.clone_refused": "coordinator.worker.cause.cloneRefused",
  "worker.pod.repository_empty": "coordinator.worker.cause.repositoryEmpty",
  "worker.pod.no_template": "coordinator.worker.cause.noTemplate",
  "worker.pod.retention_keep": "coordinator.worker.cause.retentionKeep",
  "worker.pod.no_place": "coordinator.worker.cause.noPlace",
  "worker.pod.no_node": "coordinator.worker.cause.noNode",
  "worker.pod.quota": "coordinator.worker.cause.quota",
  "worker.pod.listener_not_running": "coordinator.worker.cause.listenerNotRunning",
  "worker.pod.unreachable": "coordinator.worker.cause.unreachable",
  [WAITS_FOR_ROOM]: "coordinator.worker.cause.waitingForRoom",
  "worker.pod.revoked": "coordinator.worker.cause.revoked",
  "worker.pod.lost": "coordinator.worker.cause.lost",
  [NOT_RESUMED]: "coordinator.worker.cause.notResumed",
};

/** The catalog key of a cause; one this build does not know says so. */
export function podCauseKey(cause: string): MessageId {
  return Object.hasOwn(CAUSES, cause) ? CAUSES[cause]! : "coordinator.worker.cause.unknown";
}

const STATES: Readonly<Record<Exclude<WorkerPodState, "running">, { icon: string; text: MessageId }>> = {
  starting: { icon: "progress-clock", text: "coordinator.worker.starting" },
  unreachable: { icon: "lan-disconnect", text: "coordinator.worker.unreachable" },
  checking: { icon: "magnify", text: "coordinator.worker.checking" },
  kept: { icon: "content-save-alert-outline", text: "coordinator.worker.kept" },
  releasing: { icon: "delete-clock-outline", text: "coordinator.worker.releasing" },
};

/** Only the user can decide about it: it is kept for its unsaved work, or it cannot be reached. */
export const isUsers = (pod: WorkerPodView | null | undefined): pod is WorkerPodView => pod?.state === "kept" || pod?.state === "unreachable";

/** The user may do something about it: so too when an open worker has no pod (#2968), which asks nothing of them. */
export const isOffered = (pod: WorkerPodView | null | undefined): pod is WorkerPodView => pod?.without_pod != null || isUsers(pod);

/**
 * What the board says of the pod of `task`'s worker (#2968 FR-012): nothing while it has none and needs none, nor when the
 * task itself says that it waits for room, unless there is a cause to tell.
 */
export function podOnBoard({ pod, waiting }: Pick<TaskRow, "pod" | "waiting">): WorkerPodView | null | undefined {
  const without = pod?.without_pod;
  if (!without || pod.cause) return pod;
  const saysItself = without.coming_back == null || (without.coming_back === "waiting_for_room" && waiting?.cause === "machine");
  return saysItself ? null : pod;
}

/** What a pod's state shows; nothing while its worker runs with its session, or in a state this build does not know. */
export function podMark(pod: WorkerPodView): { icon: string; text: MessageId; values?: { attempt: number } } | undefined {
  if (pod.state === "starting" && pod.attempt) return { icon: STATES.starting.icon, text: "coordinator.worker.startingAttempt", values: { attempt: pod.attempt } };
  const without = pod.without_pod;
  if (without && pod.state !== "releasing") {
    if (without.coming_back === "waiting_for_room") return { icon: "timer-sand", text: "coordinator.worker.comesBack.waitingForRoom" };
    if (without.coming_back) return { icon: STATES.starting.icon, text: "coordinator.worker.comesBack.starting" };
    return { icon: "content-save-outline", text: pod.state === "kept" ? "coordinator.worker.withoutPod" : "coordinator.worker.openWithoutPod" };
  }
  if (pod.state === "unreachable" && pod.cause === WAITS_FOR_ROOM) return { icon: "timer-sand", text: "coordinator.worker.waitingForRoom" };
  if (pod.state === "running" && pod.cause === NOT_RESUMED) return { icon: "alert-circle-outline", text: "coordinator.worker.notResumed" };
  return Object.hasOwn(STATES, pod.state) ? STATES[pod.state as keyof typeof STATES] : undefined;
}

/** The limits of a pod's `size` in words, such as `2 GiB, 2 CPUs` (#3079). */
const podSizeText = (t: Translator["t"], ...quantities: string[]): string => quantities.map((q) => sizeText(t, q) ?? q).join(", ");

/**
 * The last size and the one waited for in words. With the same limits only the requests tell them apart, so both
 * are said with theirs: a raised request alone waits for room too.
 */
export function lastSizeTexts(t: Translator["t"], last: LastSizeView): { size?: string; larger?: string } {
  const limits = (p: PodSize) => podSizeText(t, p.memory, p.cpu);
  const same = last.size && last.waits_for && limits(last.size) === limits(last.waits_for);
  const said = (p: PodSize) =>
    same ? t("coordinator.worker.lastSize.withRequests", { size: limits(p), requests: podSizeText(t, p.memory_request, p.cpu_request) }) : limits(p);
  return { ...(last.size ? { size: said(last.size) } : {}), ...(last.waits_for ? { larger: said(last.waits_for) } : {}) };
}

/** What the last size of `pod` changes about its mark (#3079): what it waits for and had, or what it starts with. */
export function lastSizeMark(t: Translator["t"], pod: WorkerPodView): { icon: string; text: string; saysWhy: boolean } | undefined {
  const last = pod.last_size;
  if (last?.stage === "waits" && last.waits_for) {
    const { size, larger = "" } = lastSizeTexts(t, last);
    const text = size ? t("coordinator.worker.lastSize.waitsBoth", { larger, size }) : t("coordinator.worker.lastSize.waitsFor", { larger });
    return { icon: "timer-sand", text, saysWhy: true };
  }
  // One that cannot be reached says that instead: the choice does not change it.
  if (pod.state === "unreachable") return undefined;
  if (last?.stage === "starting") return { icon: STATES.starting.icon, text: t("coordinator.worker.lastSize.starting"), saysWhy: false };
  if (last?.stage === "had_room") return { icon: STATES.starting.icon, text: t("coordinator.worker.lastSize.hadRoom"), saysWhy: false };
  return undefined;
}
