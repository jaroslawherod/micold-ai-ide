// #2989 FR-007, FR-009: the desk's chat is the coordinator's own session; its questions are not above it.
import { act, screen, within } from "@testing-library/react-native";
import { ApiError, locationId, projectId, sessionId } from "@micold/protocol";
import { COORDINATOR_CAUSES, coordinatorCauseKey } from "../../../../src/features/coordination/coordinatorCauseKey";
import en from "../../../../src/i18n/en.json";
import pl from "../../../../src/i18n/pl.json";
import { localeStore } from "../../../../src/i18n/localeStore";
import { openDesk, press, push, run, setRuntime, withCoordinators } from "./support";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1440, height: 900, scale: 1, fontScale: 1 }) }));

beforeEach(() => {
  window.localStorage.clear();
  localeStore.getState().setLocale("en");
});

async function chat(attempts = 0) {
  const { mock, ids } = await withCoordinators("alpha");
  await openDesk(mock, { id: ids.alpha! });
  await run(mock, ids.alpha!, 0, attempts);
  return { mock, id: ids.alpha! };
}

it("shows the session with its composer, and no recovery line at the first start", async () => {
  await chat();
  expect(await screen.findByTestId("transcript-view")).toBeTruthy();
  expect(screen.getByLabelText("Prompt")).toBeTruthy();
  expect(screen.queryByTestId("coordinator-recovered")).toBeNull();
  expect(screen.queryByTestId("coordinator-composer-disabled")).toBeNull();
});

it("says that a recovered session does not restore the earlier conversation", async () => {
  await chat(1);
  expect(screen.getByTestId("coordinator-recovered")).toHaveTextContent(en["coordinator.page.recovered"]);
});

// #3064: an attempt that failed is counted for as long as the coordinator runs, also when its session comes back by itself.
it("does not say so over the earlier conversation, nor while it cannot be read", async () => {
  const { mock } = await chat(1);
  await act(async () => mock.control.dropConnection());
  expect(screen.queryByTestId("coordinator-recovered")).toBeNull();
  await act(async () => mock.control.restoreConnection());
  expect(await screen.findByTestId("coordinator-recovered")).toBeTruthy();
  const session = (await mock.api.orchestrator.getSnapshot()).sessions[0]!.id;
  await act(async () => mock.control.addPrompts(session, ["first", "second"]));
  expect(screen.queryByTestId("coordinator-recovered")).toBeNull();
});

it("shows no question above the chat", async () => {
  const { mock, id } = await chat();
  await act(async () =>
    mock.control.pushChange({
      kind: "upsert",
      entity: { type: "question", value: { request_id: "q1", coordinator: id, asker_session: "w1", subject: "Go on?", body: "", options: ["Go on"], user_only: true, created_at: 1, escalated: true, status: "pending" } },
    }),
  );
  // One card, at the side; none in the chat's column.
  expect(screen.getAllByTestId("question-q1")).toHaveLength(1);
  expect(within(screen.getByTestId("coordinator-chat")).queryByTestId("question-q1")).toBeNull();
  expect(within(screen.getByTestId("desk-side")).getByTestId("question-q1")).toBeTruthy();
});

// #2778 D18: the coordinator's own session lives in its state area, a project the snapshot tags with it.
it("shows the transcript of its session in the coordinator's state area", async () => {
  const { mock, id } = await chat();
  const snap = await mock.api.orchestrator.getSnapshot();
  const project = { ...snap.projects[0]!, id: projectId("area"), name: "alpha area", coordinator: id };
  const location = { ...snap.locations[0]!, id: locationId("area-l"), projectId: project.id };
  const session = { ...snap.sessions[0]!, id: sessionId("area-s"), locationId: location.id, state: "idle" as const };
  await setRuntime(mock, id, { state: "starting", attempts: 0 });
  await push(mock, { type: "project", value: project }, { type: "location", value: location }, { type: "session", value: session });
  await setRuntime(mock, id, { state: "running", attempts: 0, session: session.id });
  expect(screen.queryByTestId("coordinator-composer-disabled")).toBeNull();
  expect(await screen.findByTestId("transcript-view")).toBeTruthy();
  expect(screen.getByLabelText("Prompt")).toBeTruthy();
});

const panel = () => screen.getByTestId("coordinator-composer-disabled");

it.each([
  // state, its word's key, cause, start, progress
  ["not_started", "notStarted", undefined, "Start", false],
  ["failed", "failed", "session_ended", "Start again", false],
  ["failed", "failed", undefined, "Start again", false],
  ["starting", "starting", undefined, undefined, true],
  ["starting", "starting", "no_node", undefined, true],
  ["recovering", "recovering", "lost", undefined, true],
  ["removing", "removing", undefined, undefined, false],
  ["removed", "removed", undefined, undefined, false],
  ["from-the-future", "unknown", "unknown", undefined, false],
] as const)("%s (%s, cause %s) says so in the chat's place", async (state, word, cause, start, progress) => {
  const { mock, id } = await chat();
  await setRuntime(mock, id, { state, attempts: 0, ...(cause ? { cause } : {}) } as never);
  expect(screen.queryByLabelText("Prompt")).toBeNull();
  expect(panel()).toHaveTextContent(new RegExp(en[`coordinator.state.${word}`]));
  if (cause) expect(panel()).toHaveTextContent(new RegExp(en[coordinatorCauseKey(cause) as keyof typeof en]));
  expect(screen.queryByTestId("desk-start") !== null).toBe(start !== undefined);
  if (start) expect(screen.getByTestId("desk-start")).toHaveTextContent(new RegExp(`${start}$`));
  expect(screen.queryByTestId("desk-progress") !== null).toBe(progress);
});

it("starts in place, says there why it was refused, and shows the chat once it runs", async () => {
  const { mock, id } = await chat();
  await setRuntime(mock, id, { state: "failed", attempts: 1 });
  jest.spyOn(mock.api.orchestrator, "startCoordinator").mockRejectedValueOnce(new ApiError("forbidden"));
  await press("desk-start");
  expect(screen.getAllByTestId("coordinator-failure")).toHaveLength(1);
  expect(panel()).toContainElement(screen.getByTestId("coordinator-failure"));
  expect(screen.getByTestId("coordinator-failure")).toHaveTextContent(en["error.forbidden"]);
  await run(mock, id, 0, 1);
  expect(screen.getByLabelText("Prompt")).toBeTruthy();
});

it("a viewer reads why there is no chat, without a start, and that the desk is read only, once", async () => {
  const { mock, id } = await chat();
  await setRuntime(mock, id, { state: "failed", attempts: 1 });
  expect(screen.queryByTestId("coordinator-read-only")).toBeNull();
  await act(async () => mock.control.setRole("viewer"));
  expect(screen.queryByTestId("desk-start")).toBeNull();
  expect(screen.getAllByTestId("coordinator-read-only")).toHaveLength(1);
});

it("no text of the desk, a state or a cause names a daemon, a pod or a node (FR-016)", () => {
  const ours = (catalog: Record<string, string>) => Object.entries(catalog).filter(([k]) => /^(desk\.|coordinator\.(state|cause|composer|page|empty)|needsYou\.)/.test(k));
  expect(COORDINATOR_CAUSES.every((c) => coordinatorCauseKey(c) in en)).toBe(true);
  expect(ours(en).filter(([, v]) => /daemon|\bpods?\b|\bnodes?\b/i.test(v))).toEqual([]);
  expect(ours(pl).filter(([, v]) => /daemon|demon|\bpod(a|y|em|ów|ach|zie)?\b(?! (inn|w))|węz[eł]/i.test(v))).toEqual([]);
});
