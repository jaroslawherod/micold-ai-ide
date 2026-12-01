// A session's shown name (#2061 FR-013, research R7): the name the user gave it, else the label its
// daemon derived, else the translated "Untitled session".
import type { Session } from "@micold/protocol";
import type { Translator } from "../../i18n/translator";

export function sessionLabel(session: Pick<Session, "name" | "displayName">, t: Translator["t"]): string {
  return session.displayName || session.name || t("session.untitled");
}
