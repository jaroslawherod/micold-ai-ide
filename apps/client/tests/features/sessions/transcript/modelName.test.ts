// #1737: a model shows with its version, taken from the resolved id.
import { formatModelId } from "../../../../src/features/sessions/transcript/modelName";

describe("formatModelId", () => {
  it.each([
    ["claude-sonnet-5-5", "Sonnet 5.5"],
    ["claude-opus-5-5", "Opus 5.5"],
    ["claude-haiku-5-5", "Haiku 5.5"],
    ["claude-sonnet-5-6", "Sonnet 5.6"],
    ["claude-sonnet-5-6-20270101", "Sonnet 5.6"],
    ["claude-newfam-6-0", "Newfam 6.0"],
    ["claude-fable-5-2", "Fable 5.2"],
    ["claude-opus-4-7", "Opus 4.7"],
    ["claude-sonnet-4-20250514", "Sonnet 4"],
    ["claude-opus-4-1-20250805", "Opus 4.1"],
    ["claude-3-5-sonnet-20241022", "Sonnet 3.5"],
    ["claude-opus-4-7[1m]", "Opus 4.7"],
  ])("%s is %s", (id, shown) => expect(formatModelId(id)).toBe(shown));

  it("returns an id of an unknown shape as given", () => {
    expect(formatModelId("gpt-9")).toBe("gpt-9");
    expect(formatModelId("claude-sonnet-x")).toBe("claude-sonnet-x");
    expect(formatModelId("sonnet")).toBe("sonnet");
    expect(formatModelId("claude-sonnet")).toBe("claude-sonnet");
    expect(formatModelId("claude-sonnet-5-5-preview")).toBe("claude-sonnet-5-5-preview");
  });
});

it("tells two versions of one family apart", () => {
  expect(formatModelId("claude-sonnet-5-5")).not.toBe(formatModelId("claude-sonnet-5-6"));
});
