// #3545: the default test run takes its worker count from the container's CPU limit.
const { cpuLimit, maxWorkers, workersFor } = require("./support/jestWorkers");

it("reads cgroup v2's CPU limit", () => {
  expect(cpuLimit("200000 100000\n")).toBe(2);
  expect(cpuLimit("50000 100000")).toBe(0.5);
  expect(cpuLimit("max 100000\n")).toBeUndefined();
  expect(cpuLimit("")).toBeUndefined();
});

it("stays within the limit on a many-core host", () => {
  expect(workersFor(20, 2)).toBe(2);
  expect(workersFor(20, 6.5)).toBe(6);
});

it("never runs in the main process", () => {
  expect(workersFor(2, undefined)).toBe(2);
  expect(workersFor(1, undefined)).toBe(2);
  expect(workersFor(20, 0.5)).toBe(2);
});

it("leaves Jest's default where nothing limits it", () => {
  expect(workersFor(4, undefined)).toBeUndefined();
  expect(workersFor(20, undefined)).toBeUndefined();
});

it("reads a missing limit file as no limit", () => {
  const without = maxWorkers("/nonexistent/cpu.max");
  expect(without === undefined || without === 2).toBe(true);
});
