// #2996 FR-034: the server's reasons that have fixed words are said in the user's language; any other as it came.
import { readFileSync } from "fs";
import path from "path";
import { evidenceText, reasonText, REASONS, settingName, valueText } from "../../../src/features/coordination/workerTuning";
import { createTranslator } from "../../../src/i18n/translator";

const CRATES = path.join(__dirname, "../../../../../crates");
const SERVER = [
  "micold-orchestrator/src/coordination/worker_proposals.rs",
  "micold-orchestrator/src/coordination/worker_settings.rs",
  "micold-core/src/coordination/worker_settings_view.rs",
  "micold-core/src/coordination/worker_tuning/proposal.rs",
  "micold-core/src/fleet/daemon_instance/worker_settings.rs",
  "micold-core/src/fleet/worker_report.rs",
  "micold-core/src/access/credential_shape.rs",
  "micold-core/src/sessions/additions.rs",
].map((file) => readFileSync(path.join(CRATES, file), "utf8")).join("\n").replace(/\\\n\s*/g, "");
const en = createTranslator("en").t;
const pl = createTranslator("pl").t;

it.each(Object.keys(REASONS))("the server still says %j, and Polish has its own words", (why) => {
  expect(SERVER).toContain(`"${why}"`);
  expect(reasonText(pl, why)).not.toBe(why);
});

it("says a reason with values in it in the user's words", () => {
  for (const said of ['"{} is {} now, no longer {}"', '"the largest limit was lowered to {above}, below the proposed value"', '"the cluster refused it: {why}"']) expect(SERVER).toContain(said);
  expect(reasonText(en, "memory is 5Gi now, no longer 4Gi")).toBe("Memory limit is 5\u00a0GiB now, no longer 4\u00a0GiB");
  expect(reasonText(pl, "model is opus now, no longer default")).toBe("Model: teraz Opus, a nie wartość domyślna CLI AI");
  expect(reasonText(en, "the largest limit was lowered to 6Gi, below the proposed value")).toBe("the largest limit was lowered to 6\u00a0GiB, below the proposed value");
  expect(reasonText(pl, "the cluster refused it: no such object")).toBe("klaster odmówił: no such object");
});

it("says why a text or a variable is not used, and what is there now", () => {
  for (const said of ['"set by the repository {repository}"', '"one value has at most {MAX_TEXT_BYTES} bytes, and this one has {size}"', '"a skill is the text of ', '"a hook is {', '"an MCP server is {', '"a {what} of 1 line"', '"a {what} of {lines} lines"']) expect(SERVER).toContain(said);
  expect(reasonText(en, "set by the repository github.com/acme/app")).toBe("the repository github.com/acme/app sets it itself");
  expect(reasonText(pl, "one value has at most 65536 bytes, and this one has 70000")).toMatch(/^jedna wartość ma najwyżej 65.536 bajtów, a ta ma 70.000$/);
  expect(reasonText(en, "a skill is the text of a SKILL.md; a header")).toBe("it does not have the form of a skill");
  expect(reasonText(en, 'a hook is {"hooks": {}}')).toBe("it does not have the form of a hook");
  expect(reasonText(en, 'an MCP server is {"command"}')).toBe("it does not have the form of an MCP server");
  expect(reasonText(en, "instructions is a text of 2 lines now, no longer none")).toBe("Extra instructions is 2 lines now, no longer none");
  expect(reasonText(pl, "skill:tests is none now, no longer a text of 1 line")).toBe("Umiejętność tests: teraz brak, a nie 1 wiersz");
  expect(reasonText(en, "env:MODE is default now, no longer none")).toBe("Variable MODE is default now, no longer none");
  expect(reasonText(en, "env:MODE is  now, no longer a")).toBe("Variable MODE is empty now, no longer a");
  expect(reasonText(pl, "env:MODE is a now, no longer ")).toBe("Zmienna MODE: teraz a, a nie pusta wartość");
});

it("names the texts, the variables and the additions, and their values", () => {
  expect(["startup_script", "instructions", "env:CARGO_HOME", "skill:tests", "hook:fmt", "mcp_server:docs", "later:x", "constructor"].map((s) => settingName(en, s))).toEqual([
    "Start-up script", "Extra instructions", "Variable CARGO_HOME", "Skill tests", "Hook fmt", "MCP server docs", "later:x", "constructor",
  ]);
  expect(valueText(en, "startup_script", "a\nb\n")).toBe("2 lines");
  expect(valueText(en, "skill:tests", "a\nb")).toBe("2 lines");
  expect(valueText(en, "hook:fmt", null)).toBe("none");
  // What a variable is set to is no word of the server.
  for (const own of ["default", "unknown", "unavailable", "4"]) expect(valueText(en, "env:MODE", own)).toBe(own);
  expect([valueText(en, "env:MODE", ""), valueText(pl, "env:MODE", "")]).toEqual(["empty", "pusta wartość"]);
  expect(valueText(en, "env:MODE", "x".repeat(81))).toBe(`${"x".repeat(80)}…`);
  expect(valueText(en, "env:MODE", "a\nb")).toBe("2 lines");
});

it("keeps a reason that it does not know", () => {
  expect(reasonText(pl, "something new")).toBe("something new");
  expect(reasonText(pl, "constructor")).toBe("constructor");
});

// #3110: the memory request beside the limit.
it("tells the memory limit from the memory request, and a request of the project from one that follows", () => {
  expect(["memory", "memory_request"].map((s) => settingName(en, s))).toEqual(["Memory limit", "Memory request"]);
  expect(["memory", "memory_request"].map((s) => settingName(pl, s))).toEqual(["Limit pamięci", "Żądanie pamięci"]);
  expect(valueText(en, "memory_request", "2Gi")).toBe("2\u00a0GiB");
  expect([valueText(en, "memory_request", null), valueText(en, "memory", null)]).toEqual(["none of its own", "the administrator's default"]);
  expect(valueText(en, "memory_request", "unknown")).toBe("cannot be read now");
});

it("says why a request and a limit do not fit, and what a request was", () => {
  for (const said of ['"the memory request can be at most the memory limit in force, {}"', '"the project\'s memory request, {}, would be above this memory limit: change the request first"', '"the memory limit"']) expect(SERVER).toContain(said);
  expect(reasonText(en, "the memory request can be at most the memory limit in force, 6Gi")).toBe("the memory request can be at most the memory limit in force, 6\u00a0GiB");
  expect(reasonText(pl, "the memory request can be at most the memory limit in force, 6Gi")).toMatch(/^żądanie pamięci .* 6\u00a0GiB$/);
  expect(reasonText(en, "the project's memory request, 4Gi, would be above this memory limit: change the request first")).toBe("the project's memory request, 4\u00a0GiB, would be above this memory limit: change the request first");
  expect(reasonText(pl, "the project's memory request, 4Gi, would be above this memory limit: change the request first")).toMatch(/^żądanie pamięci tego projektu, 4\u00a0GiB, /);
  expect(reasonText(en, "memory_request is 5Gi now, no longer the memory limit")).toBe("Memory request is 5\u00a0GiB now, no longer the same as the limit");
  expect(reasonText(pl, "memory_request is the memory limit now, no longer 5Gi")).toBe("Żądanie pamięci: teraz tyle samo co limit, a nie 5\u00a0GiB");
});

it("says the request that a piece of evidence was measured under, and that nobody knew it", () => {
  const cited = { id: "e", kind: "evicted_for_memory", count: 1, first_at: 1, last_at: 1, measured: "", value_in_force: "6Gi" } as const;
  const said = (request: string | null | undefined, t = en) => evidenceText(t, { ...cited, request_in_force: request }, "now", undefined);
  expect(said("2Gi")).toBe("Evicted by the cluster for want of memory · once · last now · limit 6\u00a0GiB · request 2\u00a0GiB");
  expect(said("unknown")).toMatch(/ · limit 6\u00a0GiB · request not known$/);
  expect(said("unknown", pl)).toMatch(/ · żądanie nieznane$/);
  for (const absent of [undefined, null]) expect(said(absent)).toMatch(/ · limit 6\u00a0GiB$/);
});
