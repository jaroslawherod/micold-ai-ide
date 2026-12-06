// The name a worktree is shown by (2198 FR-001): the project's default worktree reads "default worktree"
// wherever the client names it, the others by their own name.
import type { Location } from "@micold/protocol";
import type { Translator } from "../../i18n/translator";

export function locationTitle(location: Pick<Location, "name" | "isDefault">, t: Translator["t"]): string {
  return location.isDefault ? t("worktree.default") : location.name;
}
