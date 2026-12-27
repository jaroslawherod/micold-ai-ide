/**
 * @jest-environment node
 */
// #2778 M1 (T005): a coordinator's runtime in words (FR-006, FR-007) and the no-timer rule for its
// views (FR-041).
import { readdirSync, readFileSync } from "fs";
import path from "path";
import en from "../../../src/i18n/en.json";
import pl from "../../../src/i18n/pl.json";
import { daemonId, projectId, type Project } from "@micold/protocol";
import {
  COORDINATOR_CAUSES,
  composerState,
  coordinatorMark,
  coordinatorCauseKey,
  coordinatorStateKey,
  projectLabel,
} from "../../../src/features/coordination/coordinatorCauseKey";

const catalogs = {
  en: en as Record<string, string>,
  pl: pl as Record<string, string>,
};
// "pod" is also a Polish preposition, so each language has its own words.
const DAEMON_WORDS: Record<string, RegExp> = {
  en: /daemon|\bpods?\b|node|instance/i,
  pl: /demon|instancj|węz/i,
};

describe("coordinatorCauseKey", () => {
  it("has a line for every cause the server sends, in both languages, none naming a daemon", () => {
    expect(COORDINATOR_CAUSES.sort()).toEqual([
      "lost",
      "no_node",
      "no_place",
      "owned",
      "quota",
      "session_ended",
      "start_failed",
      "unavailable",
      "unknown",
      "waiting",
    ]);
    for (const cause of COORDINATOR_CAUSES) {
      const key = coordinatorCauseKey(cause);
      expect(key).toMatch(/^coordinator\.cause\./);
      for (const [locale, catalog] of Object.entries(catalogs)) {
        expect([locale, catalog[key]]).toEqual([locale, expect.any(String)]);
        expect(catalog[key]).not.toMatch(DAEMON_WORDS[locale]!);
      }
    }
    expect(new Set(COORDINATOR_CAUSES.map(coordinatorCauseKey)).size).toBe(
      COORDINATOR_CAUSES.length,
    );
  });

  it("reads a cause or a state it does not know as unknown, never the raw text", () => {
    expect(coordinatorCauseKey("coordinator.pod.lost")).toBe(
      "coordinator.cause.unknown",
    );
    expect(coordinatorStateKey("paused")).toBe("coordinator.state.unknown");
  });
});

describe("composerState", () => {
  it("takes a goal only while running with a session", () => {
    expect(
      composerState({ state: "running", attempts: 0, session: "s1" }),
    ).toEqual({ enabled: true, start: false, startAgain: false });
    expect(composerState({ state: "running", attempts: 0 }).enabled).toBe(
      false,
    );
  });

  it.each([
    "not_started",
    "starting",
    "recovering",
    "failed",
    "removing",
    "removed",
  ])("is closed while %s, saying the state", (state) => {
    const shown = composerState({ state, attempts: 1 });
    expect(shown.enabled).toBe(false);
    expect(shown.reason).toEqual({
      id: "coordinator.composer.disabled",
      state: coordinatorStateKey(state),
    });
    expect(shown.startAgain).toBe(state === "failed");
    expect(shown.start).toBe(state === "not_started");
  });

  it("names the cause when there is one", () => {
    expect(
      composerState({ state: "failed", attempts: 3, cause: "start_failed" })
        .reason,
    ).toEqual({
      id: "coordinator.composer.disabledCause",
      state: "coordinator.state.failed",
      cause: "coordinator.cause.startFailed",
    });
  });
});

describe("FR-041: the coordinator views poll nothing", () => {
  const src = path.resolve(__dirname, "../../../src");
  const files = [
    ...readdirSync(path.join(src, "features/coordination"), { withFileTypes: true })
      .filter((e) => e.isFile())
      .map((e) => path.join(src, "features/coordination", e.name)),
    path.join(src, "features/workspaces/ProjectRepositories.tsx"),
  ];
  it.each(files.map((f) => [path.relative(src, f), f]))(
    "%s has no timer",
    (_, file) => {
      expect(readFileSync(file, "utf8")).not.toMatch(
        /\bset(Interval|Timeout)\s*\(/,
      );
    },
  );
});

// FR-007, SC-004: the page names a coordinator's projects without their daemon.
describe("projectLabel", () => {
  const project = (identity: string, name: string, coordinator?: string) =>
    ({
      id: projectId(name),
      daemonId: daemonId("d"),
      name,
      identity,
      ...(coordinator ? { coordinator } : {}),
    }) as Project;
  it("names a project the snapshot holds by its name", () => {
    expect(
      projectLabel("local:d:/srv/app", [project("local:d:/srv/app", "app")]),
    ).toBe("app");
  });
  it("shows a local project it does not hold by its path, without the daemon", () => {
    expect(projectLabel("local:d:/srv/app", [])).toBe("/srv/app");
    expect(
      projectLabel("local:d:/srv/app", [
        project("local:d:/srv/app", "area", "c1"),
      ]),
    ).toBe("/srv/app");
  });
  it("shows a remote identity as it is", () => {
    expect(projectLabel("remote:github.com/acme-org/app", undefined)).toBe(
      "remote:github.com/acme-org/app",
    );
  });
});

// #2989 research R10: the state dot of a coordinator, from the same state its word names.
describe("coordinatorMark", () => {
  it.each([
    ["running", "●", "success", false],
    ["starting", "●", "muted", true],
    ["recovering", "●", "attention", true],
    ["not_started", "○", "muted", false],
    ["failed", "✕", "error", false],
    ["removing", "■", "muted", false],
    ["removed", "■", "muted", false],
    ["a_later_state", "○", "muted", false],
  ])("marks %s", (state, glyph, tone, pulse) => {
    expect(coordinatorMark(state)).toEqual({ glyph, tone, pulse, label: coordinatorStateKey(state) });
  });
});
