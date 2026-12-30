// What a suggestion found and what to change, by its rule and key (#3141, spec FR-021).
import type { TokenRule } from "@micold/protocol";
import type { MessageId } from "../../../i18n/catalog";
import type { Translator } from "../../../i18n/translator";

const THINGS: Record<string, MessageId> = {
  tool: "tokenUse.suggest.what.neverTool",
  server: "tokenUse.suggest.what.neverServer",
  skill: "tokenUse.suggest.what.neverSkill",
  agent: "tokenUse.suggest.what.neverAgent",
};

export function suggestionText(t: Translator["t"], rule: TokenRule, key: string): { what: string; change: string } {
  const say = (what: MessageId, change: MessageId, values?: Record<string, string>) => ({ what: t(what, values), change: t(change) });
  switch (rule) {
    case "oversized_output":
      return say("tokenUse.suggest.what.oversizedOutput", "tokenUse.suggest.change.oversizedOutput", { key });
    case "read_again":
      return say("tokenUse.suggest.what.readAgain", "tokenUse.suggest.change.readAgain", { key });
    case "never_used": {
      // `<thing>:<name>`; a name may have a colon of its own.
      const colon = key.indexOf(":");
      return say(THINGS[key.slice(0, colon)] ?? "tokenUse.suggest.what.neverTool", "tokenUse.suggest.change.neverUsed", { name: key.slice(colon + 1) });
    }
    case "cache_rebuilt":
      return key === "changed"
        ? say("tokenUse.suggest.what.rebuiltChanged", "tokenUse.suggest.change.rebuiltChanged")
        : say("tokenUse.suggest.what.rebuiltPause", "tokenUse.suggest.change.rebuiltPause");
    case "subagent_return":
      return say("tokenUse.suggest.what.subagentReturn", "tokenUse.suggest.change.subagentReturn", { key });
    case "ci_fixes":
      return say("tokenUse.suggest.what.ciFixes", "tokenUse.suggest.change.ciFixes");
  }
}
