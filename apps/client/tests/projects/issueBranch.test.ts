// #2061 T077: the branch an issue names matches the desktop's issue naming (crates/micold-core
// naming.rs: `naming_for_issue`, `derive`, `name_from_title`, `slugify`).
import { issueBranch, nameFromTitle, slugify, ticketBranch, typeForLabels } from "../../src/features/projects/issueBranch";

describe("issue branch naming", () => {
  it("slugifies like the daemon", () => {
    expect(slugify("  Login: crash!! on É ")).toBe("login-crash-on");
    expect(slugify("CON")).toBe("con-wt");
    expect(slugify("???")).toBe("");
    expect(slugify("\u212Aelvin İstanbul")).toBe("elvin-stanbul");
  });

  it("keeps whole leading words of a long title within 50, else cuts the slug", () => {
    const title = "Make the settings dialog remember the last tab the user picked across restarts";
    const name = nameFromTitle(title);
    expect(slugify(name).length).toBeLessThanOrEqual(50);
    expect(title.startsWith(name)).toBe(true);
    expect(nameFromTitle("a".repeat(60))).toBe("a".repeat(50));
    expect(nameFromTitle("!!!")).toBe("");
  });

  it("types an issue by its first mapped label, ignoring case, else feat", () => {
    expect(typeForLabels(["Bug", "enhancement"])).toBe("fix");
    expect(typeForLabels(["documentation"])).toBe("docs");
    expect(typeForLabels(["question"])).toBe("feat");
    expect(typeForLabels([" Documentation "])).toBe("docs");
  });

  it("names the branch {type}/{number}_{name}", () => {
    expect(issueBranch({ number: 42, title: "Login crashes on an empty password", labels: ["bug"] })).toBe("fix/42_login-crashes-on-an-empty-password");
    expect(issueBranch({ number: 7, title: "???", labels: [] })).toBe("feat/7_issue");
  });

  it("names a Jira ticket's branch {type}/{key}_{name}, typed by its issue type or labels", () => {
    expect(ticketBranch({ key: "ABC-7", title: "Login fails", labels: [], typeName: "Bug" })).toBe("fix/abc-7_login-fails");
    expect(ticketBranch({ key: "ABC-8", title: "Write the guide", labels: ["Documentation"], typeName: "Story" })).toBe("docs/abc-8_write-the-guide");
    expect(ticketBranch({ key: "ABC-9", title: "New thing", labels: [] })).toBe("feat/abc-9_new-thing");
  });
});

describe("the daemon's own label mapping (#2061 M5d)", () => {
  const mapping = [
    { label: "Defect", type: "fix" },
    { label: "ci", type: "ci" },
  ];
  it("types by the given mapping, ignoring case, and falls back to feat when nothing matches", () => {
    expect(typeForLabels(["defect"], mapping)).toBe("fix");
    expect(typeForLabels(["bug"], mapping)).toBe("feat");
    expect(typeForLabels(["x"], [])).toBe("feat");
  });
  it("names issue and ticket branches by it", () => {
    expect(issueBranch({ number: 3, title: "Fix it", labels: ["CI"] }, mapping)).toBe("ci/3_fix-it");
    expect(ticketBranch({ key: "A-1", title: "Fix it", labels: [], typeName: "Defect" }, mapping)).toBe("fix/a-1_fix-it");
  });
});
