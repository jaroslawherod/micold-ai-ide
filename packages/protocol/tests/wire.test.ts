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
