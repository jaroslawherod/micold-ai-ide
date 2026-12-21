// A warning above 85% of a daemon's memory limit (#2383, FR-013, FR-014): a daemon with no
// cgroup figures (no snapshot) shows nothing and no error. Plain React Native, one code path.
import type { MemorySnapshot } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { NoticeBanner } from "../../components/NoticeBanner";

/** The share of the limit in use above which the banner shows (strictly greater). */
export const MEMORY_WARNING_PERCENT = 85;

export const memoryWarns = (memory: MemorySnapshot | null | undefined): memory is MemorySnapshot =>
  memory != null && memory.percent_used > MEMORY_WARNING_PERCENT;

export function MemoryBanner({ daemonName, memory }: { daemonName: string; memory: MemorySnapshot | null | undefined }) {
  const t = useT();
  if (!memoryWarns(memory)) return null;
  return <NoticeBanner testID="memory-banner" text={t("sidebar.memoryWarning", { daemon: daemonName, percent: memory.percent_used, limit: memory.limit_mib })} />;
}
