import {
  TYPE,
  parse,
  type MessageFormatElement,
} from "@formatjs/icu-messageformat-parser";
import en from "../../src/i18n/en.json";
import pl from "../../src/i18n/pl.json";
import { errorMessageId } from "../../src/platform/api/errors";

function argumentNames(
  elements: MessageFormatElement[],
  into = new Set<string>(),
): Set<string> {
  for (const el of elements) {
    if (el.type === TYPE.literal || el.type === TYPE.pound) continue;
    if (el.type === TYPE.tag) {
      argumentNames(el.children, into);
      continue;
    }
    into.add(el.value);
    if (el.type === TYPE.plural || el.type === TYPE.select) {
      for (const option of Object.values(el.options))
        argumentNames(option.value, into);
    }
  }
  return into;
}

function pluralCategories(message: string): string[] {
  const out: string[] = [];
  const walk = (els: MessageFormatElement[]) => {
    for (const el of els) {
      if (el.type === TYPE.plural) {
        out.push(...Object.keys(el.options));
        Object.values(el.options).forEach((o) => walk(o.value));
      }
    }
  };
  walk(parse(message));
  return out;
}

describe("message catalogs", () => {
  it("parse as ICU messages", () => {
    for (const message of [...Object.values(en), ...Object.values(pl)]) {
      expect(() => parse(message)).not.toThrow();
    }
  });

  it("have every key of the orchestrator's GitHub tokens section in English and Polish (#2126, FR-014)", () => {
    const ids = Object.keys(en).filter(
      (id) =>
        id.startsWith("settings.orchestratorTokens.") ||
        [
          "common.remove",
          "error.forbidden",
          "error.duplicateName",
          "error.invalidName",
          "error.invalidOwner",
          "error.invalidToken",
        ].includes(id),
    );
    expect(ids.length).toBeGreaterThanOrEqual(26);
    expect(ids.filter((id) => !(id in pl))).toEqual([]);
  });

  it("have every key of the provider sign-in screen in English and Polish (#1733 M3, FR-022)", () => {
    const ids = [
      "uninvited",
      "rateLimited",
      "expired",
      "removed",
      "redirecting",
      "completing",
      "invalidInvite",
      "localNoLink",
      "localLinkUsed",
    ].map((k) => `signin.${k}`);
    expect(ids.filter((id) => !(id in en))).toEqual([]);
    expect(ids.filter((id) => !(id in pl))).toEqual([]);
  });

  it("have every key of the full-screen Settings cards in English and Polish (#2277, SC-008)", () => {
    const ids = [
      "settings.close",
      "settings.card.expand",
      "settings.card.inSection",
      "settings.card.collapse",
      "settings.project.sectionHint",
      "settings.project.repository.title",
      "settings.project.repository.save",
      "settings.project.jira.save",
      "settings.project.token.title",
      "settings.project.placements.title",
      "settings.project.placements.hint",
      "settings.project.add.title",
    ];
    expect(ids.filter((id) => !(id in en))).toEqual([]);
    expect(ids.filter((id) => !(id in pl))).toEqual([]);
    expect(
      ["settings.sections.open", "settings.back"].filter(
        (id) => id in en || id in pl,
      ),
    ).toEqual([]);
  });

  it("have every Polish id in English", () => {
    const missing = Object.keys(pl).filter((id) => !(id in en));
    expect(missing).toEqual([]);
  });

  it("have equal placeholder names in English and Polish for each shared id", () => {
    for (const [id, message] of Object.entries(pl)) {
      const source = (en as Record<string, string>)[id];
      expect(source).toBeDefined();
      expect([...argumentNames(parse(message))].sort()).toEqual(
        [...argumentNames(parse(source as string))].sort(),
      );
    }
  });

  it("give Polish plurals one, few, many and other", () => {
    const plurals = Object.entries(pl).filter(
      ([, m]) => pluralCategories(m).length > 0,
    );
    expect(plurals.length).toBeGreaterThan(0);
    for (const [, message] of plurals) {
      expect(pluralCategories(message).sort()).toEqual([
        "few",
        "many",
        "one",
        "other",
      ]);
    }
  });

  it("use area.id keys", () => {
    for (const id of Object.keys(en))
      expect(id).toMatch(/^[a-z][a-zA-Z]*(\.[a-zA-Z]+)+$/);
  });

  // FR-015, SC-007: the strings #1732's web client added, each in both languages.
  const NEW_KEYS = [
    "connection.connecting",
    "connection.reconnecting",
    "connection.unreachable.title",
    "connection.unreachable.body",
    "connection.retry",
    "sidebar.sessionUnreachable",
    "session.unreachable",
    "session.refresh",
    "session.content.label",
    "session.content.loading",
    "session.content.empty",
    "session.content.failed",
    "session.content.truncated",
    "session.role.user",
    "session.role.assistant",
    "session.role.system",
    "session.entry.toolCall",
    "session.entry.toolResult",
    "session.entry.status",
  ];

  it("translate every string of the real connection and content views", () => {
    for (const id of NEW_KEYS) {
      expect((en as Record<string, string>)[id]).toBeTruthy();
      expect((pl as Record<string, string>)[id]).toBeTruthy();
      expect((pl as Record<string, string>)[id]).not.toBe(
        (en as Record<string, string>)[id],
      );
    }
  });

  it("have an error line for every error code, in both languages", () => {
    for (const code of [
      "malformed",
      "unknown_type",
      "terminal_not_supported",
      "not_found",
      "daemon_unreachable",
      "timeout",
      "internal",
      "project_busy",
      "refused",
      "unavailable",
      "unauthenticated",
    ] as const) {
      const id = errorMessageId(code);
      expect((en as Record<string, string>)[id]).toBeTruthy();
      expect((pl as Record<string, string>)[id]).toBeTruthy();
    }
  });

  // #2175 M16: the upstream credential refusals read in both languages and differ between them.
  it("have an error line for every upstream credential refusal, in both languages", () => {
    for (const code of [
      "upstream_name_taken",
      "invalid_upstream_name",
      "invalid_upstream_url",
      "invalid_upstream_auth",
      "invalid_upstream_value",
      "upstream_unsupported",
    ] as const) {
      const id = errorMessageId(code);
      expect((en as Record<string, string>)[id]).toBeTruthy();
      expect((pl as Record<string, string>)[id]).toBeTruthy();
      expect((pl as Record<string, string>)[id]).not.toBe(
        (en as Record<string, string>)[id],
      );
    }
  });

  // #3074 FR-006: daemons are not the user's to look after, so no text sends a user to do it.
  it("tell no user to add, start, enroll or configure a daemon, nor to go to a section for them", () => {
    const told = {
      en: [/Settings\s*[>→›,]\s*\**Daemons/i, /\b(add|start|enrol|enroll|configure|provision|reconnect)\b[^.:;]*\bdaemons?\b/i],
      pl: [/Ustawienia(ch)?\s*[>→›,]\s*\**D(a)?emony/i, /\b(dodaj|uruchom|zarejestruj|skonfiguruj|połącz)\b[^.:;]*\bda?emon/i],
    };
    for (const [locale, catalog] of [["en", en], ["pl", pl]] as const) {
      const found = Object.entries(catalog).filter(([id, text]) => !id.startsWith("refusal.") && told[locale].some((r) => r.test(text)));
      expect(found).toEqual([]);
    }
    const section = (id: string) => /^(settings\.(daemons|enroll|startup)|provisioned|stepProgress)\./.test(id);
    expect(Object.keys(en).filter(section)).toEqual([]);
    expect(Object.keys(pl).filter(section)).toEqual([]);
  });

  // #2168: a settings string has one id. Two ids that read the same in both languages are one value
  // kept twice, unless one is a section's title and the other a control named after it.
  it("hold each settings string once", () => {
    const meant = [
      ["settings.open", "settings.title"],
      ["settings.githubTokens.field", "settings.githubTokens.title"],
    ].map((pair) => pair.join(" "));
    const seen = new Map<string, string>();
    const repeated: string[] = [];
    for (const [id, message] of Object.entries(en as Record<string, string>)) {
      const value = `${message}\u0000${(pl as Record<string, string>)[id]}`;
      const first = seen.get(value);
      if (first === undefined) seen.set(value, id);
      else if (
        (first.startsWith("settings.") || id.startsWith("settings.")) &&
        !meant.includes([first, id].sort().join(" "))
      )
        repeated.push(`${first} = ${id}`);
    }
    expect(repeated).toEqual([]);
  });

  // #2082: a not_found also answers a project or worktree request, so it must not say "session".
  it("words not_found for any item, not only a session", () => {
    const id = errorMessageId("not_found");
    expect((en as Record<string, string>)[id]).not.toMatch(/session/i);
    expect((pl as Record<string, string>)[id]).not.toMatch(/sesj/i);
  });

  // #1956 FR-009: the Runs screen's text exists in both languages.
  it("has every runs.* id in English and Polish, at least 14 of them (#1956, FR-009)", () => {
    const ids = (c: object) => Object.keys(c).filter((id) => id.startsWith("runs.")).sort();
    expect(ids(en).length).toBeGreaterThanOrEqual(14);
    expect(ids(pl)).toEqual(ids(en));
  });
});
