// #2989 FR-014: the main screen notifies of a session that needs the user and of a failed setup, as the
// former one did, and offers to allow notifications.
import { act, fireEvent, screen } from "@testing-library/react-native";
import type { Session } from "@micold/protocol";
import { localeStore } from "../../../../src/i18n/localeStore";
import { routerCalls } from "../../../support/mockRouter";
import { openDesk, press, run, withCoordinators } from "./support";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: () => ({ width: 1440, height: 900, scale: 1, fontScale: 1 }) }));

// The real one loads the router with `import()`, which Jest cannot run; `desk.spec.ts` presses a real one.
const mockOpened = jest.fn();
jest.mock("../../../../src/features/coordination/desk/address", () => ({ ...jest.requireActual("../../../../src/features/coordination/desk/address"), openCoordinator: (id: string) => mockOpened(id) }));

class FakeNotification {
  static permission: NotificationPermission = "granted";
  static shown: FakeNotification[] = [];
  static requestPermission = jest.fn(async () => (FakeNotification.permission = "granted"));
  onclick: (() => void) | null = null;
  constructor(readonly title: string) {
    FakeNotification.shown.push(this);
  }
}
const titles = () => FakeNotification.shown.map((n) => n.title);

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  localeStore.getState().setLocale("en");
  FakeNotification.shown = [];
  FakeNotification.permission = "granted";
  (globalThis as Record<string, unknown>).Notification = FakeNotification;
});
afterEach(() => {
  delete (globalThis as Record<string, unknown>).Notification;
});

async function desk() {
  const { mock, ids } = await withCoordinators("alpha");
  await openDesk(mock, { id: ids.alpha! });
  const own = await run(mock, ids.alpha!, 0);
  const snap = await mock.api.orchestrator.getSnapshot();
  const flag = (s: Session) => act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...s, attention: true } } }));
  return { mock, snap, own, flag };
}

it("notifies of a session that needs the user, and a press opens it; the coordinator's own is in view", async () => {
  const { snap, own, flag } = await desk();
  await flag(snap.sessions.find((s) => s.id === own)!);
  expect(titles()).toEqual([]);
  const other = snap.sessions.find((s) => s.id !== own)!;
  await flag(other);
  expect(titles()).toEqual(["A session needs you"]);
  await act(async () => FakeNotification.shown[0]!.onclick?.());
  expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: "/sessions", params: { session: other.id } });
});

it("a press on another coordinator's own session opens its desk", async () => {
  const { mock, ids } = await withCoordinators("alpha", "beta");
  await openDesk(mock, { id: ids.alpha! });
  await run(mock, ids.alpha!, 0);
  const theirs = await run(mock, ids.beta!, 1);
  const session = (await mock.api.orchestrator.getSnapshot()).sessions.find((s) => s.id === theirs)!;
  await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...session, attention: true } } }));
  expect(titles()).toEqual(["A session needs you"]);
  await act(async () => FakeNotification.shown[0]!.onclick?.());
  expect(mockOpened).toHaveBeenLastCalledWith(ids.beta);
});

it("notifies of a setup run that fails, and a press opens the project's Setup", async () => {
  const { mock, snap } = await desk();
  const project = snap.projects[0]!;
  const location = snap.locations.find((l) => l.projectId === project.id)!;
  await act(async () => {
    await mock.api.orchestrator.setProjectSetup(project.daemonId, project.id, "exit 1 # fail");
    await mock.api.orchestrator.runSetup({ daemon: project.daemonId, project: project.id, location: location.id });
  });
  expect(titles()).toEqual(["Setup failed"]);
  await act(async () => FakeNotification.shown[0]!.onclick?.());
  expect(screen.getByTestId("project-setup-dialog")).toBeTruthy();
});

it("offers to allow notifications until the browser was asked", async () => {
  FakeNotification.permission = "default";
  await desk();
  await press("attention-allow");
  expect(FakeNotification.requestPermission).toHaveBeenCalled();
  expect(screen.queryByTestId("attention-allow")).toBeNull();
});

it("keeps a half-typed message and answer when the desk is mounted afresh", async () => {
  const { mock, ids } = await withCoordinators("alpha");
  const open = async () => {
    await openDesk(mock, { id: ids.alpha! });
    await run(mock, ids.alpha!, 0);
  };
  await open();
  await act(async () => void fireEvent.changeText(screen.getByLabelText("Prompt"), "a long goal"));
  await screen.unmount();
  await open();
  expect(screen.getByLabelText("Prompt").props.value).toBe("a long goal");
});
