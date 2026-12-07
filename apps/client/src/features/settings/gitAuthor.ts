// A project's git author form (#2261, FR-003, FR-004): a convenience mirror of the orchestrator's
// `GitIdentity::new` (`project_registry.rs`), which stays authoritative. Trims both fields; the
// name is checked before the email; nothing is sent on an error.
import type { MessageId } from "../../i18n/catalog";

export type GitAuthor = { name: string; email: string };
export type GitAuthorCheck = { ok: true; author: GitAuthor | null } | { ok: false; field: "name" | "email"; message: MessageId };

const hasControl = (s: string) => [...s].some((c) => c.charCodeAt(0) < 32 || (c.charCodeAt(0) >= 127 && c.charCodeAt(0) <= 159));
const hasSpace = (s: string) => /\s/.test(s);

export function validateGitAuthor(name: string, email: string): GitAuthorCheck {
  const n = name.trim();
  const e = email.trim();
  if (n === "" && e === "") return { ok: true, author: null };
  if (n === "") return { ok: false, field: "name", message: "settings.orchestratorProjects.git.nameRequired" };
  if (hasControl(n)) return { ok: false, field: "name", message: "settings.orchestratorProjects.git.nameInvalid" };
  if (e === "") return { ok: false, field: "email", message: "settings.orchestratorProjects.git.emailRequired" };
  const at = e.indexOf("@");
  if (at <= 0 || at === e.length - 1 || hasSpace(e) || hasControl(e)) {
    return { ok: false, field: "email", message: "settings.orchestratorProjects.git.emailInvalid" };
  }
  return { ok: true, author: { name: n, email: e } };
}
