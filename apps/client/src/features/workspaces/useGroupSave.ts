// A project card group's own request (#2277 FR-014): busy, failure and a save that answers with the
// registry's new list. Shared by the groups of `ProjectCard`.
import type { GithubTokenEntry, RegistryPatch, RegistryProjectEntry } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useRequest } from "../../platform/api/useRequest";

/** A group's own request: busy, failure and a save that answers with the registry's new list. */
export function useGroupSave(project: RegistryProjectEntry, beginSave: () => (list: RegistryProjectEntry[]) => void, onTokens?: (tokens: GithubTokenEntry[]) => void) {
  const { orchestrator } = useApi();
  const { busy, failure, run } = useRequest();
  const save = (patch: RegistryPatch, after?: () => void) => {
    const onList = beginSave();
    run(
      async () => {
        const list = await orchestrator.updateProject(project.identity, patch);
        if (onTokens && patch.token !== undefined) onTokens(await orchestrator.listGithubTokens());
        return list;
      },
      (list) => {
        onList(list);
        after?.();
      },
    );
  };
  return { busy, failure, save };
}
