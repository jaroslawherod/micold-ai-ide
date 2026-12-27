// #2174 T040 (FR-022, contracts/location-parent.md): a location's parent worktree crosses the wire as
// `parent_id` and reaches the client as `Location.parentId`; absent or null is no parent.
import type * as Wire from "../src/generated/client-api";
import { changeFromWire, snapshotFromWire } from "../src/wire";

const wireLocation = (extra: Partial<Wire.Location>): Wire.Location => ({
  id: "d1:p1#fix-login",
  project_id: "d1:p1",
  name: "fix-login",
  branch: "fix/login",
  is_default: false,
  ...extra,
});

const snapshotOf = (locations: Wire.Location[]): Wire.Snapshot => ({ epoch: 1, seq: 1, daemons: [], projects: [], locations, sessions: [] });

describe("wire.ts maps a location's parent (#2174)", () => {
  it("maps parent_id to parentId", () => {
    const [location] = snapshotFromWire(snapshotOf([wireLocation({ parent_id: "d1:p1#feature-auth" })])).locations;
    expect(location!.parentId).toBe("d1:p1#feature-auth");
  });

  it.each([
    ["absent", {}],
    ["null", { parent_id: null }],
  ])("leaves parentId out when parent_id is %s", (_name, extra) => {
    const [location] = snapshotFromWire(snapshotOf([wireLocation(extra)])).locations;
    expect(location).not.toHaveProperty("parentId");
  });

  it("maps parent_id in a change batch's location upsert", () => {
    const change = changeFromWire({
      seq: 2,
      kind: "upsert",
      entity: { type: "location", value: wireLocation({ parent_id: "d1:p1#feature-auth" }) },
    } as Wire.Change);
    expect(change).toMatchObject({ kind: "upsert", entity: { type: "location", value: { parentId: "d1:p1#feature-auth" } } });
  });
});

// #2344 T005 (FR-006, FR-009): the session row's model choice reaches the client as `Session.model`.
const wireSession = (extra: Partial<Wire.Session>): Wire.Session => ({
  id: "s9",
  location_id: "d1:p1#",
  name: "s",
  kind: "structured",
  state: "idle",
  reachable: true,
  ...extra,
});

describe("wire.ts maps a session's model (#2344)", () => {
  it("maps model to Session.model", () => {
    const snapshot = { ...snapshotOf([]), sessions: [wireSession({ model: "opus" })] };
    expect(snapshotFromWire(snapshot).sessions[0]!.model).toBe("opus");
  });

  it("leaves model out for the default", () => {
    const snapshot = { ...snapshotOf([]), sessions: [wireSession({})] };
    expect(snapshotFromWire(snapshot).sessions[0]).not.toHaveProperty("model");
  });
});

// #1957 M1: a provisioned daemon crosses the wire unchanged, in the snapshot and in a change batch.
const wireProvisioned: Wire.ProvisionedSummary = { id: "pv1", name: "dev", kind: "kubernetes", desired: "running", state: "running" };

describe("wire.ts maps a provisioned daemon (#1957)", () => {
  it("passes the snapshot's provisioned list through", () => {
    expect(snapshotFromWire({ ...snapshotOf([]), provisioned: [wireProvisioned] }).provisioned).toEqual([wireProvisioned]);
  });

  it("leaves provisioned out when the list is empty", () => {
    expect(snapshotFromWire({ ...snapshotOf([]), provisioned: [] })).not.toHaveProperty("provisioned");
  });

  it("maps a provisioned upsert", () => {
    const change = changeFromWire({ seq: 3, kind: "upsert", entity: { type: "provisioned", value: wireProvisioned } } as Wire.Change);
    expect(change).toEqual({ seq: 3, kind: "upsert", entity: { type: "provisioned", value: wireProvisioned } });
  });

  it("maps a provisioned remove", () => {
    const change = changeFromWire({ seq: 4, kind: "remove", entity: { type: "provisioned", id: "pv1" } } as Wire.Change);
    expect(change).toEqual({ seq: 4, kind: "remove", entity: { type: "provisioned", id: "pv1" } });
  });
});

// #2778 D18: a coordinator's state area reaches the client tagged with its coordinator; a user
// project carries no tag.
describe("wire.ts maps a project's coordinator (#2778 D18)", () => {
  const wireProject = (extra: Partial<Wire.Project>): Wire.Project => ({ id: "d1:p1", daemon_id: "d1", name: "p1", ...extra });
  it("maps coordinator to Project.coordinator", () => {
    const snapshot = { ...snapshotOf([]), projects: [wireProject({ coordinator: "c1" })] };
    expect(snapshotFromWire(snapshot).projects[0]!.coordinator).toBe("c1");
  });

  it("leaves coordinator out for a user project", () => {
    const snapshot = { ...snapshotOf([]), projects: [wireProject({})] };
    expect(snapshotFromWire(snapshot).projects[0]).not.toHaveProperty("coordinator");
  });
});
