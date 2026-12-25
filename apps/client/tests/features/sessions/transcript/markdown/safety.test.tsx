// 2377 T017-T018 (US2, FR-004 to FR-006, FR-014, SC-002): untrusted markdown never builds HTML, never
// sets `href`, never renders an image, and opens only http, https and mailto links, through
// `openExternalLink`.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { daemonId, projectId, sessionId, type TranscriptEvent } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { Markdown } from "../../../../../src/features/sessions/transcript/markdown";
import { TranscriptView } from "../../../../../src/features/sessions/transcript/TranscriptView";
import { localeStore } from "../../../../../src/i18n/localeStore";
import { openExternalLink } from "../../../../../src/platform/openLink";
import { buildTheme } from "../../../../../src/theme/buildTheme";
import { renderWithApi } from "../../../../support/renderWithApi";

jest.mock("../../../../../src/platform/openLink", () => ({ openExternalLink: jest.fn() }));

type Node = { type: string; props: Record<string, unknown>; children: (Node | string)[] };
const nodes = (): Node[] => {
  const found: Node[] = [];
  const walk = (n: Node) => {
    found.push(n);
    for (const c of n.children) if (typeof c !== "string") walk(c);
  };
  if (screen.root) walk(screen.root as unknown as Node);
  return found;
};
const allText = () =>
  nodes()
    .filter((n) => n.type === "Text")
    .flatMap((t) => t.children.filter((c): c is string => typeof c === "string"))
    .join("");

const HOSTILE = [
  "<script>alert(1)</script>",
  "<img src=x onerror=alert(1)>",
  '<iframe src="https://e.x">',
  '<a href="javascript:alert(1)">x</a>',
  "[x](javascript:alert(1))",
  "[x](JaVaScRiPt:alert(1))",
  "[x](data:text/html,<script>alert(1)</script>)",
  "[x](vbscript:msgbox(1))",
  "[x](java&#9;script:alert(1))",
  "![a](javascript:alert(1))",
  "![a](data:image/png;base64,AAA)",
  "<style>*{display:none}</style>",
];
const HTML = /^</;

/** Nothing active: no safe link, no image, no `href`; HTML shows as written. */
function expectInert(source: string) {
  expect(screen.queryAllByTestId("md-link")).toHaveLength(0);
  const all = nodes();
  expect(all.filter((n) => n.type === "Image" || n.type === "RCTImageView")).toHaveLength(0);
  expect(all.filter((n) => "href" in n.props)).toHaveLength(0);
  if (HTML.test(source)) expect(allText()).toContain(source);
}

describe("hostile markdown (SC-002)", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it.each(HOSTILE)("renders %s as inert assistant text", async (source) => {
    await renderWithApi(<Markdown source={source} />).view;
    expectInert(source);
  });

  it("renders the corpus inert as the user's own message (FR-014)", async () => {
    const mock = createMockApi();
    const listeners = new Set<(e: TranscriptEvent) => void>();
    mock.api.orchestrator.openTranscript = () => ({ close: () => {}, onEvent: (cb) => (listeners.add(cb), () => listeners.delete(cb)) });
    await renderWithApi(<TranscriptView daemon={daemonId("d1")} project={projectId("p1")} sessionId={sessionId("s1")} />, mock).view;
    await act(async () => {});
    const entries = HOSTILE.map((text, i) => ({ seq: i + 1, role: "user" as const, kind: "text" as const, text }));
    await act(async () => [...listeners].forEach((cb) => cb({ type: "opened", entries })));
    expect(screen.getAllByTestId("transcript-entry")).toHaveLength(HOSTILE.length);
    for (const source of HOSTILE) expectInert(source);
  });
});

describe("safe links and images (FR-005, FR-006)", () => {
  const theme = buildTheme("light");
  const show = async (source: string) => {
    await renderWithApi(<Markdown source={source} />).view;
  };
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    jest.mocked(openExternalLink).mockClear();
  });

  it("renders an https link in the primary color that opens through openExternalLink", async () => {
    await show("[x](https://e.x)");
    const link = screen.getByTestId("md-link");
    expect(screen.getAllByTestId("md-link")).toHaveLength(1);
    expect(link.props.accessibilityRole).toBe("link");
    expect(StyleSheet.flatten(link.props.style as never)?.color).toBe(theme.colors.primary);
    expect("href" in link.props).toBe(false);
    await fireEvent.press(link);
    expect(openExternalLink).toHaveBeenCalledTimes(1);
    expect(openExternalLink).toHaveBeenCalledWith("https://e.x");
  });

  it("makes a mailto target and a bare GFM autolink links", async () => {
    await show("[m](mailto:a@b.c) and https://e.x");
    expect(screen.getAllByTestId("md-link")).toHaveLength(2);
  });

  it("shows relative and anchor links as plain text with no handler", async () => {
    await show("[r](./rel) and [a](#top)");
    expect(screen.queryAllByTestId("md-link")).toHaveLength(0);
    expect(allText()).toBe("r and a");
    expect(nodes().filter((n) => typeof n.props.onPress === "function")).toHaveLength(0);
  });

  it("shows an image as its alt text with a link to an http(s) source, never loading it", async () => {
    await show("![alt](https://e.x/i.png)");
    expect(allText()).toContain("alt");
    const links = screen.getAllByTestId("md-link");
    expect(links).toHaveLength(1);
    expect(links[0]!.props.accessibilityLabel).toBe("Image source: alt");
    await fireEvent.press(links[0]!);
    expect(openExternalLink).toHaveBeenCalledWith("https://e.x/i.png");
    expect(nodes().filter((n) => n.type === "Image" || n.type === "RCTImageView")).toHaveLength(0);
  });

  it("shows a placeholder for an image with empty alt", async () => {
    await show("![](https://e.x/i.png)");
    expect(allText()).toContain("Image");
    expect(screen.getAllByTestId("md-link")).toHaveLength(1);
  });

  // Review A M1: keyboard activation, decoded destinations, badges, alt text from tokens.
  it("opens a focused link on Enter", async () => {
    await show("[x](https://e.x)");
    const preventDefault = jest.fn();
    await fireEvent(screen.getByTestId("md-link"), "keyDown", { key: "Tab", preventDefault });
    expect(openExternalLink).not.toHaveBeenCalled();
    await fireEvent(screen.getByTestId("md-link"), "keyDown", { key: "Enter", preventDefault });
    expect(openExternalLink).toHaveBeenCalledWith("https://e.x");
    expect(preventDefault).toHaveBeenCalledTimes(1);
  });

  it("decodes character references in a destination before the policy checks it", async () => {
    await show("[r](https://e.x/r?a=1&amp;b=2) [bad](&#106;avascript:alert(1))");
    expect(screen.getAllByTestId("md-link")).toHaveLength(1);
    await fireEvent.press(screen.getByTestId("md-link"));
    expect(openExternalLink).toHaveBeenCalledWith("https://e.x/r?a=1&b=2");
  });

  it("shows an image inside a link as alt text, with only the outer link", async () => {
    await show("[![CI](https://b.x/x.svg)](https://ci.x/run)");
    const links = screen.getAllByTestId("md-link");
    expect(links).toHaveLength(1);
    expect(allText()).toBe("CI");
    await fireEvent.press(links[0]!);
    expect(openExternalLink).toHaveBeenCalledWith("https://ci.x/run");
  });

  it("takes an image's alt from its parsed text, not its markup", async () => {
    await show("![the *new* flow \\[v2\\]](https://e.x/i.png)");
    expect(screen.getByTestId("md-link").props.accessibilityLabel).toBe("Image source: the new flow [v2]");
  });

  it("gives an image with a mailto or javascript source no link", async () => {
    await show("![one](mailto:a@b.c) ![two](javascript:x)");
    expect(allText()).toContain("one");
    expect(allText()).toContain("two");
    expect(screen.queryAllByTestId("md-link")).toHaveLength(0);
  });
});
