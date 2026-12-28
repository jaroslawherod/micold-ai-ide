// #3074 T022 (FR-015): what the client says while no daemon is online, from the user's rows of the snapshot and
// whether provisioning is offered (contracts/ui.md): waited for, failed with its cause, or none connected.
import React from "react";
import { AccessibilityInfo } from "react-native";
import { act, screen } from "@testing-library/react-native";
import { ApiError, daemonId, projectId, type ProvisionedSummary, type Snapshot } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { noDaemonOf, useNoDaemon } from "../../../src/features/fleet/noDaemon";
import { NoDaemonNotice } from "../../../src/features/fleet/NoDaemonNotice";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { useT } from "../../../src/i18n/IntlProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { renderWithApi } from "../../support/renderWithApi";
import { expectFailed, expectLoading } from "../../support/reads";
import { openPanels } from "../../support/settings";

type Row = Partial<ProvisionedSummary>;
const row = (id: string, state: string, over: Row = {}): ProvisionedSummary => ({ id: `prov-${id}`, name: `daemon-${id}`, kind: "kubernetes", desired: "running", state, ...over });
const failure = (cause: string, reason = `why ${cause}`) => ({ failure: { step: "await_pod" as const, cause, reason, elapsed_ms: 1 } });
const snapshot = (provisioned: ProvisionedSummary[], daemons: Snapshot["daemons"] = []): Snapshot => ({ seq: 0, daemons, projects: [], locations: [], sessions: [], provisioned });
const onDaemon = (id: string, over: { coordinator?: string } = {}) => (snap: Snapshot): Snapshot => ({ ...snap, projects: [{ id: projectId(`p-${id}`), daemonId: daemonId(id), name: "app", ...over }] });
const listed = (id: string, status: Snapshot["daemons"][number]["status"] = "offline") => ({ id: daemonId(id), name: id, status });

/** The message as a page shows it. */
function Notice() {
  const t = useT();
  const state = useNoDaemon();
  return state ? <NoDaemonNotice t={t} state={state} /> : null;
}

const WAITING = { state: "waiting" };
const NONE = { state: "none" };
const FAILED = (cause: string) => ({ state: "failed", cause });

const TABLE: [string, Snapshot, unknown][] = [
  ["a daemon is online", snapshot([row("a", "failed", failure("internal"))], [listed("prov-a", "online")]), null],
  ["the only one failed", snapshot([row("a", "failed", failure("internal"))]), FAILED("why internal")],
  ["it failed and its next try runs", snapshot([row("a", "starting", failure("internal"))]), FAILED("why internal")],
  ["one failed and another starts", snapshot([row("a", "failed", failure("internal")), row("b", "starting")]), WAITING],
  ["the only one starts", snapshot([row("a", "starting")]), WAITING],
  ["it ran and is away", snapshot([row("a", "running")], [listed("prov-a")]), WAITING],
  ["it was refused for its version", snapshot([row("a", "version_mismatch")], [listed("prov-a", "needs-update")]), WAITING],
  ["there is none yet", snapshot([]), WAITING],
  ["only a coordinator's and its worker's exist", snapshot([row("c", "running", { role: "coordinator" }), row("w", "failed", { role: "worker", ...failure("internal") })], [listed("prov-c"), listed("prov-w")]), WAITING],
  ["a coordinator's is online and the user's failed", snapshot([row("c", "running", { role: "coordinator" }), row("a", "failed", failure("internal"))], [listed("prov-c", "online")]), FAILED("why internal")],
  ["a coordinator's with a project on it is online", onDaemon("prov-c")(snapshot([row("c", "running", { role: "coordinator" }), row("a", "failed", failure("internal"))], [listed("prov-c", "online")])), null],
  ["a coordinator's with only its state area is online", onDaemon("prov-c", { coordinator: "coord-1" })(snapshot([row("c", "running", { role: "coordinator" })], [listed("prov-c", "online")])), WAITING],
  ["a worker's with a project on it is online", onDaemon("prov-w")(snapshot([row("w", "running", { role: "worker" })], [listed("prov-w", "online")])), WAITING],
  ["only a worker's is online", snapshot([row("w", "running", { role: "worker" })], [listed("prov-w", "online")]), WAITING],
  ["a coordinator's and a self-run one are online", snapshot([row("c", "running", { role: "coordinator" })], [listed("prov-c", "online"), listed("build-box", "online")]), null],
  ["a removed one is still listed", snapshot([], [listed("prov-old")]), WAITING],
  ["only a self-run one is listed", snapshot([], [listed("build-box")]), NONE],
  ["it was stopped", snapshot([row("a", "stopped", { desired: "stopped" })]), NONE],
  ["its start was cancelled", snapshot([row("a", "failed", failure("cancelled"))]), NONE],
  ["its stop failed", snapshot([row("a", "failed", failure("stop_failed"))]), NONE],
  ["a lost one runs beside a replacement that failed", snapshot([row("a", "running", { lost: true }), row("b", "failed", failure("image_pull"))]), FAILED("why image_pull")],
  ["a lost one failed beside a replacement that is stopped", snapshot([row("a", "failed", { lost: true, ...failure("volume_replaced") }), row("b", "stopped")]), NONE],
  ["a lost one alone", snapshot([row("a", "running", { lost: true })]), WAITING],
];

describe("noDaemonOf (#3074 contracts/ui.md)", () => {
  it.each(TABLE)("%s", (_, snap, expected) => {
    expect(noDaemonOf(snap, true)).toEqual(expected);
  });

  it.each(TABLE)("without provisioning: %s", (_, snap, expected) => {
    expect(noDaemonOf(snap, false)).toEqual(expected && NONE);
  });

  it("says nothing until it is known whether provisioning is offered, except where the rows settle it", () => {
    expect(noDaemonOf(snapshot([]), undefined)).toBeNull();
    expect(noDaemonOf(snapshot([row("a", "failed", failure("internal"))]), undefined)).toBeNull();
    expect(noDaemonOf(snapshot([row("a", "stopped")]), undefined)).toEqual(NONE);
    expect(noDaemonOf(snapshot([], [listed("build-box")]), undefined)).toEqual(NONE);
  });
});

describe("NoDaemonNotice (#3074 FR-015)", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(false);
  });
  afterEach(() => {
    jest.useRealTimers();
    jest.restoreAllMocks();
    localeStore.getState().setLocale("en");
  });

  /** A mock with no project, session or online daemon, and these rows. */
  async function mockWith(rows: ProvisionedSummary[]) {
    const mock = createMockApi();
    const first = await mock.api.orchestrator.getSnapshot();
    const snap = snapshot(rows);
    jest.spyOn(mock.api.orchestrator, "getSnapshot").mockResolvedValue({ ...snap, seq: first.seq });
    return mock;
  }
  async function show(mock: ReturnType<typeof createMockApi>, copies = 1) {
    const { view } = renderWithApi(
      <SnapshotProvider>
        {Array.from({ length: copies }, (_, i) => (
          <Notice key={i} />
        ))}
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
  }
  const put = (mock: ReturnType<typeof createMockApi>, value: ProvisionedSummary) => act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "provisioned", value } }));

  it("waits, then says the failure with its cause, then that none is connected, and goes when one is online", async () => {
    const mock = await mockWith([row("a", "starting")]);
    await show(mock);
    expect(screen.getByTestId("no-daemon-waiting")).toHaveTextContent("Waiting for Micold's workspaceThis page becomes usable by itself when it is connected.");
    expect(screen.queryByRole("alert")).toBeNull();
    await put(mock, row("a", "failed", failure("image_pull", "the image cannot be pulled.")));
    expect(screen.getByRole("alert")).toHaveTextContent(/Micold could not start its workspace: the image cannot be pulled\. It is tried again by itself\.$/);
    await put(mock, row("a", "stopped", { desired: "stopped" }));
    expect(screen.getByTestId("no-daemon-none")).toHaveTextContent(/No daemon is connectedThe person who runs this install connects one\.$/);
    await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "daemon", value: listed("prov-a", "online") } }));
    expect(screen.queryByTestId(/^no-daemon-/)).toBeNull();
  });

  it("reads in Polish", async () => {
    localeStore.getState().setLocale("pl");
    const mock = await mockWith([row("a", "starting")]);
    await show(mock);
    expect(screen.getByTestId("no-daemon-waiting")).toHaveTextContent(/^Oczekiwanie na przestrzeń roboczą Micold/);
    await put(mock, row("a", "failed", failure("internal", "brak miejsca")));
    expect(screen.getByRole("alert")).toHaveTextContent(/brak miejsca\. Kolejna próba nastąpi automatycznie\.$/);
    await put(mock, row("a", "stopped"));
    expect(screen.getByTestId("no-daemon-none")).toHaveTextContent(/Żaden demon nie jest połączony/);
  });

  it("moves while it waits, and stands still with reduced motion", async () => {
    await show(await mockWith([]));
    expect(screen.getByTestId("no-daemon-progress")).toBeTruthy();
    expect(screen.queryByTestId("no-daemon-still", { includeHiddenElements: true })).toBeNull();
    screen.unmount();
    jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
    await show(await mockWith([]));
    expect(screen.queryByTestId("no-daemon-progress")).toBeNull();
    expect(screen.getByTestId("no-daemon-still", { includeHiddenElements: true })).toBeTruthy();
  });

  it("says nothing before the first snapshot and while the connection is lost", async () => {
    const mock = await mockWith([]);
    let answer: () => void = () => undefined;
    const first = await mock.api.orchestrator.getSnapshot();
    jest.spyOn(mock.api.orchestrator, "getSnapshot").mockReturnValue(new Promise((resolve) => (answer = () => resolve(first))));
    await show(mock);
    expect(screen.queryByTestId(/^no-daemon-/)).toBeNull();
    await act(async () => answer());
    expect(screen.getByTestId("no-daemon-waiting")).toBeTruthy();
    await act(async () => mock.control.dropConnection());
    expect(screen.queryByTestId(/^no-daemon-/)).toBeNull();
    await act(async () => mock.control.restoreConnection());
    expect(screen.getByTestId("no-daemon-waiting")).toBeTruthy();
  });

  it("asks once for every place that shows it, and asks again after a failed read", async () => {
    const mock = await mockWith([]);
    jest.useFakeTimers();
    const ask = jest.spyOn(mock.api.orchestrator, "listProvisioners").mockRejectedValueOnce(new ApiError("timeout"));
    await show(mock, 3);
    expect(ask).toHaveBeenCalledTimes(1);
    expect(screen.queryByTestId(/^no-daemon-/)).toBeNull();
    await act(async () => jest.advanceTimersByTime(5_000));
    expect(ask).toHaveBeenCalledTimes(2);
    expect(screen.getAllByTestId("no-daemon-waiting")).toHaveLength(3);
  });

  // #3109 (FR-006, FR-009): in Settings only Integrations says it, so only Integrations asks.
  describe("in Settings", () => {
    const held = (mock: ReturnType<typeof createMockApi>) => {
      const asks: { answer(): void; fail(): void }[] = [];
      const ask = jest.spyOn(mock.api.orchestrator, "listProvisioners").mockImplementation(
        () => new Promise((resolve, reject) => asks.push({ answer: () => resolve([{ kind: "kubernetes", offered: true }] as never), fail: () => reject(new ApiError("timeout")) })),
      );
      return { ask, answer: (at: number) => act(async () => asks[at]!.answer()), fail: (at: number) => act(async () => asks[at]!.fail()) };
    };

    it("is asked by an open Integrations only, once", async () => {
      const mock = await mockWith([]);
      const { ask, answer } = held(mock);
      const { show: open } = await openPanels("account", mock);
      for (const id of ["appearance", "projects", "coordinators", "tokens", "users"] as const) await open(id);
      expect(ask).not.toHaveBeenCalled();
      await open("integrations");
      await answer(0);
      expect(screen.getByTestId("no-daemon-waiting")).toBeTruthy();
      await open("account");
      await open("integrations");
      expect(ask).toHaveBeenCalledTimes(1);
      expect(screen.getByTestId("no-daemon-waiting")).toBeTruthy();
    });

    it("lands while hidden, and a return while it is asked sends no second request", async () => {
      const mock = await mockWith([]);
      const { ask, answer } = held(mock);
      const { show: open } = await openPanels("integrations", mock);
      await open("account");
      await open("integrations");
      await open("account");
      expect(ask).toHaveBeenCalledTimes(1);
      await answer(0);
      expect(screen.getByTestId("no-daemon-waiting", { includeHiddenElements: true })).toBeTruthy();
    });

    it("is not tried again while hidden, and at once on a return", async () => {
      const mock = await mockWith([]);
      jest.useFakeTimers();
      const { ask, fail } = held(mock);
      const { show: open } = await openPanels("integrations", mock);
      await fail(0);
      await open("account");
      await act(async () => jest.advanceTimersByTime(20_000));
      expect(ask).toHaveBeenCalledTimes(1);
      await open("integrations");
      expect(ask).toHaveBeenCalledTimes(2);
      // Failed while hidden: no try is planned until the return.
      await open("account");
      await fail(1);
      await act(async () => jest.advanceTimersByTime(20_000));
      expect(ask).toHaveBeenCalledTimes(2);
      await open("integrations");
      await fail(2);
      await act(async () => jest.advanceTimersByTime(5_000));
      expect(ask).toHaveBeenCalledTimes(4);
    });

    // #3109 (FR-008).
    it("shows an indicator until the first answer, the reason after a refusal while it is tried again, then the message", async () => {
      const mock = await mockWith([]);
      jest.useFakeTimers();
      const { ask, answer, fail } = held(mock);
      await openPanels("integrations", mock);
      expectLoading("settings-integrations", "Integrations");
      await fail(0);
      expectFailed("settings-integrations", "Integrations");
      await act(async () => jest.advanceTimersByTime(5_000));
      expect(ask).toHaveBeenCalledTimes(2);
      expectFailed("settings-integrations", "Integrations");
      await answer(1);
      expect(screen.queryByTestId(/^settings-integrations-(loading|failed)$/)).toBeNull();
      expect(screen.getByTestId("no-daemon-waiting")).toBeTruthy();
    });

    it("shows neither while the connection is lost", async () => {
      const mock = await mockWith([]);
      held(mock);
      await openPanels("integrations", mock);
      await act(async () => mock.control.dropConnection());
      expect(screen.queryByTestId(/^settings-integrations-(loading|failed)$/)).toBeNull();
      expect(screen.queryByRole("progressbar")).toBeNull();
    });
  });

  it("does not ask while a daemon is online", async () => {
    const mock = createMockApi();
    const ask = jest.spyOn(mock.api.orchestrator, "listProvisioners");
    await show(mock);
    expect(ask).not.toHaveBeenCalled();
  });

  it("counts an orchestrator that predates provisioning as one that offers none", async () => {
    const mock = await mockWith([]);
    jest.spyOn(mock.api.orchestrator, "listProvisioners").mockRejectedValue(new ApiError("unknown_type"));
    await show(mock);
    expect(screen.getByTestId("no-daemon-none")).toBeTruthy();
  });
});
