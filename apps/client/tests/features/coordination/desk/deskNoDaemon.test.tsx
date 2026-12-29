// #3133: a coordinator's own daemon takes no session of a person, but it does the desk's work. The state is
// the one of kind row L26: the only user's daemon stopped, the coordinator running on its own pod.
import { screen } from "@testing-library/react-native";
import { daemonId, projectId, type ProvisionedSummary } from "@micold/protocol";
import { localeStore } from "../../../../src/i18n/localeStore";
import { openDesk, withCoordinators, type Mock } from "./support";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);

beforeEach(() => localeStore.getState().setLocale("en"));

const user: ProvisionedSummary = { id: "prov-u", name: "daemon-u", kind: "kubernetes", desired: "stopped", state: "stopped" };
const pod: ProvisionedSummary = { id: "prov-c", name: "daemon-c", kind: "kubernetes", desired: "running", state: "running", role: "coordinator" };

/** Only the user's stopped daemon and the pod of coordinator `owner`, which holds its state area. */
async function onPod(mock: Mock, owner: string, status: "online" | "offline") {
  const snapshot = await mock.api.orchestrator.getSnapshot();
  jest.spyOn(mock.api.orchestrator, "getSnapshot").mockResolvedValue({
    ...snapshot,
    provisioned: [pod, user],
    daemons: [{ id: daemonId("prov-c"), name: "daemon-c", status }],
    projects: [{ id: projectId("area"), daemonId: daemonId("prov-c"), name: "area", coordinator: owner }],
  });
}

async function desk(status: "online" | "offline", areaOf?: string) {
  const { mock, ids } = await withCoordinators("alpha");
  await onPod(mock, areaOf ?? ids.alpha!, status);
  await openDesk(mock, { id: ids.alpha! });
}

it("says nothing of a daemon while the shown coordinator's is online", async () => {
  await desk("online");
  expect(screen.queryByTestId("no-daemon-none")).toBeNull();
});

it("says that none is connected while the shown coordinator's daemon is offline", async () => {
  await desk("offline");
  expect(screen.getByTestId("no-daemon-none")).toBeTruthy();
});

it("says that none is connected while only another coordinator's daemon is online", async () => {
  await desk("online", "other");
  expect(screen.getByTestId("no-daemon-none")).toBeTruthy();
});
