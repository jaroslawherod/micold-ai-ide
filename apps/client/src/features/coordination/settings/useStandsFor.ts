// The "Default" and the source lines of a coordinator's setting, from what each of its projects says (#3247).
import { useT } from "../../../i18n/IntlProvider";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { projectLabel } from "../coordinatorCauseKey";
import { standsForOf } from "./standsFor";

/** What one of the coordinator's projects says itself, and whether that is the installation's default. */
export interface ProjectValue {
  identity: string;
  /** As shown. */
  value: string;
  installation: boolean;
}

/** What "Default" stands for, and where the value in force comes from; `set` where the coordinator has its own. */
export function useStandsFor(own: readonly ProjectValue[], set: boolean): { standsFor: string | null; source: string[] } {
  const t = useT();
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const standsFor = standsForOf(t, own.map((p) => p.value));
  const sourceOf = (installation: boolean) => t(installation ? "coordinatorSettings.source.installation" : "coordinatorSettings.source.project");
  if (own.length === 0) return { standsFor, source: [t("coordinatorSettings.noProjects")] };
  if (set) return { standsFor, source: [t("coordinatorSettings.source.coordinator")] };
  if (new Set(own.map((p) => p.value)).size === 1) return { standsFor, source: [sourceOf(own.every((p) => p.installation))] };
  return { standsFor, source: own.map((p) => t("coordinatorSettings.source.of", { project: projectLabel(p.identity, projects), value: p.value, source: sourceOf(p.installation) })) };
}
