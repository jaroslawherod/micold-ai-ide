// #2996 FR-034: the server's reasons that have fixed words are said in the user's language; any other as it came.
import { readFileSync } from "fs";
import path from "path";
import { reasonText, REASONS } from "../../../src/features/coordination/workerTuning";
import { createTranslator } from "../../../src/i18n/translator";

const CRATES = path.join(__dirname, "../../../../../crates");
const SERVER = [
  "micold-orchestrator/src/coordination/worker_proposals.rs",
  "micold-orchestrator/src/coordination/worker_settings.rs",
  "micold-core/src/coordination/worker_settings_view.rs",
  "micold-core/src/coordination/worker_tuning/proposal.rs",
  "micold-core/src/fleet/daemon_instance/worker_settings.rs",
].map((file) => readFileSync(path.join(CRATES, file), "utf8")).join("\n");
const en = createTranslator("en").t;
const pl = createTranslator("pl").t;

it.each(Object.keys(REASONS))("the server still says %j, and Polish has its own words", (why) => {
  expect(SERVER).toContain(`"${why}"`);
  expect(reasonText(pl, why)).not.toBe(why);
});

it("says a reason with values in it in the user's words", () => {
  for (const said of ['"{} is {} now, no longer {}"', '"the largest limit was lowered to {above}, below the proposed value"', '"the cluster refused it: {why}"']) expect(SERVER).toContain(said);
  expect(reasonText(en, "memory is 5Gi now, no longer 4Gi")).toBe("Memory is 5\u00a0GiB now, no longer 4\u00a0GiB");
  expect(reasonText(pl, "model is opus now, no longer default")).toBe("Model: teraz Opus, a nie wartość domyślna CLI AI");
  expect(reasonText(en, "the largest limit was lowered to 6Gi, below the proposed value")).toBe("the largest limit was lowered to 6\u00a0GiB, below the proposed value");
  expect(reasonText(pl, "the cluster refused it: no such object")).toBe("klaster odmówił: no such object");
});

it("keeps a reason that it does not know", () => {
  expect(reasonText(pl, "something new")).toBe("something new");
  expect(reasonText(pl, "constructor")).toBe("constructor");
});
