// #2381 M3 (contracts/primitives.md): the primitives kit in light and dark. The last block renders every
// variant of every primitive in one tree: the kit's gallery page, as a test.
import React, { type ReactElement } from "react";
import { AccessibilityInfo, StyleSheet, View } from "react-native";
import { PaperProvider } from "react-native-paper";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react-native";
import { IntlProvider } from "../../src/i18n/IntlProvider";
import { buildTheme, type Scheme } from "../../src/theme/buildTheme";
import { colors, shape, spacing, typeScale } from "../../src/theme/tokens.generated";
import { ChoiceGroup } from "../../src/ui/ChoiceGroup";
import { depth } from "../../src/platform/dialogStack";
import { OverflowMenu } from "../../src/ui/OverflowMenu";
import { AppBanner, AppButton, AppCard, AppChip, AppDialog, AppListRow, AppLoading, AppPill, AppPopover, AppSpan, SwitchRow, AppTabPanel, AppTable, AppTabs, AppText, AppTextField, ReadNote, SettingOrigin, ShareBar } from "../../src/ui";
import { PopoverLink } from "../../src/ui/PopoverLink";

const flat = (el: { props: { style?: unknown } }) => StyleSheet.flatten(el.props.style as object) as Record<string, unknown>;

/** The style a key ends up in, looking at the element and then its ancestors (Paper puts a button's fill on an outer surface). */
function styleOf(el: { props: { style?: unknown }; parent: unknown }, key: string): unknown {
  for (let n = el as { props: { style?: unknown }; parent: unknown } | null; n; n = n.parent as typeof n) {
    const v = flat(n)[key];
    if (v !== undefined) return v;
  }
  return undefined;
}

async function show(ui: ReactElement, scheme: Scheme) {
  await act(async () => {
    render(<PaperProvider theme={buildTheme(scheme)}>{ui}</PaperProvider>);
  });
}

describe.each(["light", "dark"] as const)("primitives kit (%s)", (scheme) => {
  const c = colors[scheme];

  describe("AppText", () => {
    it.each([
      ["title", "titleLarge"],
      ["heading", "titleMedium"],
      ["body", "bodyMedium"],
      ["bodyStrong", "titleSmall"],
      ["label", "labelLarge"],
      ["caption", "bodySmall"],
      ["bodyLarge", "bodyLarge"],
      ["labelMedium", "labelMedium"],
      ["labelSmall", "labelSmall"],
    ] as const)("role %s uses the %s type role", async (role, token) => {
      await show(<AppText role={role} testID="t">x</AppText>, scheme);
      const s = flat(screen.getByTestId("t"));
      expect(s.fontSize).toBe(typeScale[token].size);
      expect(s.lineHeight).toBe(typeScale[token].lineHeight);
    });

    it("defaults to body in onSurface and takes its colour from the tone", async () => {
      await show(<><AppText testID="d">a</AppText><AppText tone="muted" testID="m">b</AppText><AppText tone="danger" testID="e">c</AppText><AppText tone="accent" testID="p">d</AppText></>, scheme);
      expect(flat(screen.getByTestId("d")).fontSize).toBe(typeScale.bodyMedium.size);
      expect(flat(screen.getByTestId("d")).color).toBe(c.onSurface);
      expect(flat(screen.getByTestId("m")).color).toBe(c.onSurfaceVariant);
      expect(flat(screen.getByTestId("e")).color).toBe(c.error);
      expect(flat(screen.getByTestId("p")).color).toBe(c.primary);
    });

    it("takes the colour of the surface it sits on from the tone", async () => {
      await show(<><AppText tone="onSelected" testID="s">a</AppText><AppText tone="onSecondary" testID="n">b</AppText><AppText tone="onError" testID="e">c</AppText></>, scheme);
      expect(flat(screen.getByTestId("s")).color).toBe(c.onPrimaryContainer);
      expect(flat(screen.getByTestId("n")).color).toBe(c.onSecondaryContainer);
      expect(flat(screen.getByTestId("e")).color).toBe(c.onErrorContainer);
    });

    it("announces a change politely when live", async () => {
      await show(<AppText live testID="l">x</AppText>, scheme);
      expect(screen.getByTestId("l").props.accessibilityLiveRegion).toBe("polite");
    });

    it("code is mono at the bodySmall size", async () => {
      await show(<AppText role="code" testID="c">ls</AppText>, scheme);
      const s = flat(screen.getByTestId("c"));
      expect(s.fontFamily).toMatch(/Mono/);
      expect(s.fontSize).toBe(typeScale.bodySmall.size);
    });

    it("takes italic, an alignment and an accessibility role, a title's header role unless told otherwise", async () => {
      await show(<><AppText italic align="center" accessibilityRole="alert" testID="i">x</AppText><AppText role="heading" testID="h">y</AppText></>, scheme);
      expect(flat(screen.getByTestId("i"))).toMatchObject({ fontStyle: "italic", textAlign: "center" });
      expect(screen.getByTestId("i").props.accessibilityRole).toBe("alert");
      expect(screen.getByTestId("h").props.accessibilityRole).toBe("header");
    });
  });

  it("AppTable draws its header muted and its rows", async () => {
    await show(<AppTable testID="table" label="Workers" columns={[{ id: "task", label: "Task", flex: 1 }]} rows={[{ key: "a", cells: [<AppText key="c">Fix it</AppText>] }]} />, scheme);
    expect(styleOf(screen.getByText("Task"), "color")).toBe(colors[scheme].onSurfaceVariant);
    expect(styleOf(screen.getByTestId("table-head-task").parent as never, "borderColor")).toBe(colors[scheme].outlineVariant);
  });

  it("AppPopover shows its anchor alone until opened", async () => {
    await show(
      <AppPopover label="Details" testID="pop" anchor={({ open }) => <AppButton testID="anchor" label="Open" onPress={open} />}>
        <AppText testID="inside">content</AppText>
      </AppPopover>,
      scheme,
    );
    expect(screen.queryByTestId("inside")).toBeNull();
    await act(async () => fireEvent.press(screen.getByTestId("anchor")));
    expect(screen.getByTestId("pop").props).toMatchObject({ role: "dialog", accessibilityLabel: "Details" });
    expect(screen.getByTestId("inside")).toBeTruthy();
  });

  it("AppText says its accessibility label in place of the text", async () => {
    await show(<AppText accessibilityLabel="PR 5, open" testID="t">#5</AppText>, scheme);
    expect(screen.getByTestId("t").props.accessibilityLabel).toBe("PR 5, open");
  });

  it("AppButton says whether the part it opens is open", async () => {
    await show(<><AppButton label="Shut" expanded={false} onPress={jest.fn()} testID="s" /><AppButton label="Open" expanded onPress={jest.fn()} testID="o" /></>, scheme);
    expect(screen.getByTestId("s").props.accessibilityState.expanded).toBe(false);
    expect(screen.getByTestId("o").props.accessibilityState.expanded).toBe(true);
  });

  it("AppTextField takes the focus when asked", async () => {
    await show(<AppTextField label="Name" value="" onChangeText={jest.fn()} autoFocus testID="f" />, scheme);
    expect(screen.getByTestId("f").props.autoFocus).toBe(true);
  });

  it("SettingOrigin says each line muted, with a link where an override has a default to go to", async () => {
    const go = jest.fn();
    await show(
      <>
        <SettingOrigin testID="plain" lines={["Global default."]} />
        <SettingOrigin testID="own" lines={["Overridden."]} links={[{ label: "See the default", href: "/settings", onPress: go, testID: "default" }]} />
      </>,
      scheme,
    );
    expect(flat(within(screen.getByTestId("plain")).getByText("Global default.")).color).toBe(c.onSurfaceVariant);
    await act(async () => void fireEvent.press(screen.getByTestId("default")));
    expect(go).toHaveBeenCalled();
  });

  it("a PopoverLink follows its address and closes the popover", async () => {
    const go = jest.fn();
    await show(
      <AppPopover label="Details" testID="pop" anchor={({ open }) => <AppButton testID="anchor" label="Open" onPress={open} />}>
        <PopoverLink label="Settings" href="/settings" testID="link" onPress={go} />
      </AppPopover>,
      scheme,
    );
    await act(async () => void fireEvent.press(screen.getByTestId("anchor")));
    await act(async () => void fireEvent.press(screen.getByTestId("link")));
    expect(go).toHaveBeenCalled();
    await waitFor(() => expect(screen.queryByTestId("pop")).toBeNull());
  });

  describe("AppSpan", () => {
    it("keeps the size and colour of the text around it, and adds only its emphasis", async () => {
      await show(<AppText role="bodyLarge"><AppSpan testID="p">a</AppSpan><AppSpan bold italic strike testID="b">b</AppSpan></AppText>, scheme);
      expect(flat(screen.getByTestId("p"))).toEqual({});
      expect(flat(screen.getByTestId("b"))).toEqual({ fontWeight: "bold", fontStyle: "italic", textDecorationLine: "line-through" });
    });

    it("code is mono at the bodySmall size on the subtle surface; a link is the accent, underlined and pressable", async () => {
      const onPress = jest.fn();
      await show(<AppText><AppSpan code testID="c">ls</AppSpan><AppSpan link={{ onPress, label: "Docs" }} testID="l">docs</AppSpan></AppText>, scheme);
      expect(flat(screen.getByTestId("c"))).toMatchObject({ fontSize: typeScale.bodySmall.size, backgroundColor: c.surfaceVariant });
      expect(flat(screen.getByTestId("c")).fontFamily).toMatch(/Mono/);
      expect(flat(screen.getByTestId("l"))).toMatchObject({ color: c.primary, textDecorationLine: "underline" });
      await act(async () => fireEvent.press(screen.getByRole("link", { name: "Docs" })));
      expect(onPress).toHaveBeenCalledTimes(1);
    });
  });

  describe("SwitchRow", () => {
    it("says its words, names the switch with them and takes a flip", async () => {
      const flip = jest.fn();
      await show(<SwitchRow label="Words" caption="More words" value onChange={flip} testID="s" />, scheme);
      expect(screen.getByText("More words")).toBeTruthy();
      expect(screen.getByTestId("s").props.accessibilityLabel).toBe("Words. More words");
      await act(async () => void fireEvent(screen.getByTestId("s"), "valueChange", false));
      expect(flip).toHaveBeenCalledWith(false);
    });

    it("takes a press on its words, which are a larger target than the switch, unless disabled", async () => {
      const flip = jest.fn();
      await show(<><SwitchRow label="Words" caption="More" value={false} onChange={flip} /><SwitchRow label="Still" caption="More" value={false} onChange={flip} disabled /></>, scheme);
      await act(async () => void fireEvent.press(screen.getByText("Still")));
      expect(flip).not.toHaveBeenCalled();
      await act(async () => void fireEvent.press(screen.getByText("Words")));
      expect(flip).toHaveBeenCalledWith(true);
    });
  });

  describe("AppPill", () => {
    it.each([
      ["neutral", c.surfaceContainer, c.onSurfaceVariant],
      ["success", c.successContainer, c.onSuccessContainer],
      ["warning", c.warningContainer, c.onWarningContainer],
      ["error", c.errorContainer, c.onErrorContainer],
    ] as const)("%s fills with its container and writes in the text role of it", async (tone, fill, ink) => {
      await show(<AppPill tone={tone} label="Word" icon="sleep" iconTestID="ic" testID="p" textTestID="w" />, scheme);
      expect(flat(screen.getByTestId("p"))).toMatchObject({ backgroundColor: fill, borderRadius: shape.full });
      expect(flat(screen.getByTestId("w"))).toMatchObject({ color: ink, fontSize: typeScale.labelMedium.size });
      expect(screen.getByTestId("ic", { includeHiddenElements: true })).toBeTruthy();
    });

    it("is a status only when asked", async () => {
      await show(<><AppPill label="a" testID="a" /><AppPill label="b" status testID="b" /></>, scheme);
      expect(screen.getByRole("status").props.testID).toBe("b");
    });
  });

  describe("AppButton", () => {
    it.each(["primary", "tonal", "text", "destructive"] as const)("%s is a labelled button that presses", async (emphasis) => {
      const onPress = jest.fn();
      await show(<AppButton label="Go" emphasis={emphasis} onPress={onPress} />, scheme);
      await act(async () => fireEvent.press(screen.getByRole("button", { name: "Go" })));
      expect(onPress).toHaveBeenCalledTimes(1);
    });

    it("keeps a label that may be long on one line when asked", async () => {
      await show(<AppButton label="Go" oneLine onPress={() => {}} />, scheme);
      expect(screen.getByText("Go").props.numberOfLines).toBe(1);
    });

    it("fills primary with the accent and destructive with error", async () => {
      await show(<><AppButton label="P" emphasis="primary" onPress={jest.fn()} testID="p" /><AppButton label="D" emphasis="destructive" onPress={jest.fn()} testID="d" /><AppButton label="T" emphasis="tonal" onPress={jest.fn()} testID="t" /></>, scheme);
      expect(styleOf(screen.getByTestId("p"), "backgroundColor")).toBe(c.primary);
      expect(styleOf(screen.getByTestId("d"), "backgroundColor")).toBe(c.error);
      expect(styleOf(screen.getByTestId("t"), "backgroundColor")).toBe(c.secondaryContainer);
    });

    it("uses shape.medium and a 40 px target, 30 px when compact", async () => {
      await show(<><AppButton label="A" onPress={jest.fn()} testID="a" /><AppButton label="B" compact onPress={jest.fn()} testID="b" /></>, scheme);
      expect(styleOf(screen.getByTestId("a"), "borderRadius")).toBe(shape.medium);
      expect(styleOf(screen.getByTestId("a"), "minHeight")).toBe(40);
      expect(styleOf(screen.getByTestId("b"), "minHeight")).toBe(30);
    });

    it("does not press while disabled or loading, and exposes selected", async () => {
      const onPress = jest.fn();
      await show(<><AppButton label="Off" disabled onPress={onPress} /><AppButton label="Busy" loading onPress={onPress} /><AppButton label="Sel" selected onPress={onPress} /></>, scheme);
      await act(async () => fireEvent.press(screen.getByRole("button", { name: "Off" })));
      await act(async () => fireEvent.press(screen.getByRole("button", { name: "Busy" })));
      expect(onPress).not.toHaveBeenCalled();
      expect(screen.getByRole("button", { name: "Sel" })).toBeSelected();
      expect(screen.getByRole("button", { name: "Off" })).toBeDisabled();
    });
  });

  describe("AppText on an accent fill", () => {
    it("takes the onPrimary colour", async () => {
      await show(<AppText tone="onAccent">on</AppText>, scheme);
      expect(styleOf(screen.getByText("on"), "color")).toBe(c.onPrimary);
    });
  });

  describe("a chosen AppButton", () => {
    it("fills a filled one with primaryContainer (R-CHIP-1)", async () => {
      await show(<><AppButton label="on" emphasis="tonal" selected onPress={jest.fn()} /><AppButton label="off" emphasis="tonal" selected={false} onPress={jest.fn()} /></>, scheme);
      expect(styleOf(screen.getByRole("button", { name: "on" }), "backgroundColor")).toBe(c.primaryContainer);
      expect(flat(screen.getByText("on")).color).toBe(c.onPrimaryContainer);
      expect(styleOf(screen.getByRole("button", { name: "off" }), "backgroundColor")).toBe(c.secondaryContainer);
    });
  });

  describe("AppTextField", () => {
    it("shows the label, forwards typing and shows no note without error or helper", async () => {
      const onChangeText = jest.fn();
      await show(<AppTextField label="Name" value="" onChangeText={onChangeText} testID="f" />, scheme);
      await act(async () => fireEvent.changeText(screen.getByLabelText("Name"), "abc"));
      expect(onChangeText).toHaveBeenCalledWith("abc");
      expect(screen.queryByTestId("f-note")).toBeNull();
    });

    it("shows the error as text under the field, in place of the helper", async () => {
      await show(<AppTextField label="Name" value="" onChangeText={jest.fn()} error="Required" helper="Your name" testID="f" />, scheme);
      expect(screen.getByText("Required")).toBeTruthy();
      expect(screen.queryByText("Your name")).toBeNull();
    });

    it("takes a placeholder instead of a floating label, a trailing action and a dense size", async () => {
      const onPress = jest.fn();
      await show(<AppTextField label="Filter" placeholder="Filter the tree" dense value="x" onChangeText={jest.fn()} trailing={{ icon: "close", label: "Clear", onPress }} />, scheme);
      expect(screen.getByPlaceholderText("Filter the tree")).toBeTruthy();
      expect(screen.queryByText("Filter")).toBeNull();
      await act(async () => fireEvent.press(screen.getByLabelText("Clear")));
      expect(onPress).toHaveBeenCalled();
    });

    it("shows the helper when there is no error", async () => {
      await show(<AppTextField label="Name" value="" onChangeText={jest.fn()} helper="Your name" />, scheme);
      expect(screen.getByText("Your name")).toBeTruthy();
    });

    it("passes autoFocus, key presses and submit through to the input", async () => {
      const onKeyPress = jest.fn();
      const onSubmitEditing = jest.fn();
      await show(<AppTextField label="Name" value="" onChangeText={jest.fn()} autoFocus onKeyPress={onKeyPress} onSubmitEditing={onSubmitEditing} />, scheme);
      const input = screen.getByLabelText("Name");
      expect(input.props.autoFocus).toBe(true);
      await act(async () => fireEvent(input, "keyPress", { nativeEvent: { key: "ArrowDown" } }));
      await act(async () => fireEvent(input, "submitEditing"));
      expect(onKeyPress).toHaveBeenCalledWith({ nativeEvent: { key: "ArrowDown" } });
      expect(onSubmitEditing).toHaveBeenCalled();
    });
  });

  // #2381 M5.6: what the Settings screens need of the kit.
  it("gives a heading its level, a repeated field its own name and a secret no autofill", async () => {
    await show(
      <>
        <AppText role="heading" level={2} testID="h">x</AppText>
        <AppTextField label="Label" accessibilityLabel="Label 1" value="" onChangeText={jest.fn()} />
        <AppTextField label="Token" secure noAutofill value="" onChangeText={jest.fn()} />
      </>,
      scheme,
    );
    expect(screen.getByTestId("h").props["aria-level"]).toBe(2);
    expect(screen.getByLabelText("Label 1")).toBeTruthy();
    expect(screen.getByLabelText("Token").props).toMatchObject({ secureTextEntry: true, autoComplete: "off", spellCheck: false });
  });

  it("fills the chosen option of a ChoiceGroup with the primary container", async () => {
    await show(<ChoiceGroup label="Theme" value="a" options={[{ value: "a", label: "A" }, { value: "b", label: "B" }]} onChange={jest.fn()} optionTestIDPrefix="o-" />, scheme);
    expect(flat(screen.getByTestId("o-a")).backgroundColor).toBe(c.primaryContainer);
    expect(flat(screen.getByTestId("o-b")).backgroundColor).toBe("transparent");
  });

  describe("AppTextField inside another surface", () => {
    it("bare draws no outline and no label, and keeps the label as its accessible name", async () => {
      await show(<AppTextField bare label="Prompt" placeholder="Write a prompt." value="" onChangeText={jest.fn()} testID="f" />, scheme);
      expect(screen.queryByText("Prompt")).toBeNull();
      expect(screen.queryByTestId("text-input-outline")).toBeNull();
      const input = screen.getByLabelText("Prompt");
      expect(input.props.placeholder).toBe("Write a prompt.");
      expect(flat(input)).toMatchObject({ fontSize: typeScale.bodyMedium.size, paddingHorizontal: 0 });
    });

    it("passes focus, the caret and the number of lines through", async () => {
      const on = { onFocus: jest.fn(), onBlur: jest.fn(), onSelectionChange: jest.fn() };
      await show(<AppTextField bare multiline numberOfLines={3} selection={{ start: 1, end: 2 }} label="Prompt" value="abc" onChangeText={jest.fn()} {...on} />, scheme);
      const input = screen.getByLabelText("Prompt");
      expect(input.props).toMatchObject({ numberOfLines: 3, selection: { start: 1, end: 2 } });
      const caret = { nativeEvent: { selection: { start: 0, end: 0 } } };
      await act(async () => fireEvent(input, "focus"));
      await act(async () => fireEvent(input, "selectionChange", caret));
      await act(async () => fireEvent(input, "blur"));
      expect(on.onFocus).toHaveBeenCalledTimes(1);
      expect(on.onSelectionChange).toHaveBeenCalledWith(caret);
      expect(on.onBlur).toHaveBeenCalledTimes(1);
    });

    it("leaves the caret alone when no selection is given", async () => {
      await show(<AppTextField label="Prompt" value="abc" onChangeText={jest.fn()} />, scheme);
      expect("selection" in screen.getByLabelText("Prompt").props).toBe(false);
    });
  });

  describe("ShareBar", () => {
    const fill = () => flat(screen.getByTestId("bar-fill", { includeHiddenElements: true }));

    it.each([
      [0.25, "25%"],
      [1, "100%"],
      [0, "0%"],
      [1.5, "100%"],
      [-1, "0%"],
    ])("fills %s of the track as %s", async (share, width) => {
      await show(<ShareBar share={share} label="Plan" testID="bar" />, scheme);
      expect(fill().width).toBe(width);
    });

    it("is outline on surfaceContainer, xs high and round, and hidden from a screen reader", async () => {
      await show(<ShareBar share={0.5} label="Plan" testID="bar" />, scheme);
      const track = screen.getByTestId("bar", { includeHiddenElements: true });
      expect(flat(track)).toMatchObject({ height: spacing.xs, borderRadius: shape.full, backgroundColor: c.surfaceContainer });
      expect(fill().backgroundColor).toBe(c.outline);
      expect(track.props["aria-hidden"]).toBe(true);
      expect(screen.queryByTestId("bar")).toBeNull();
    });
  });

  describe("AppCard", () => {
    it("is flat: surfaceContainerLow, a 1 px outlineVariant border, shape.medium, spacing.md, no shadow", async () => {
      await show(<AppCard testID="card"><AppText>in</AppText></AppCard>, scheme);
      const s = flat(screen.getByTestId("card"));
      expect(s).toMatchObject({ backgroundColor: c.surfaceContainerLow, borderColor: c.outlineVariant, borderWidth: 1, borderRadius: shape.medium, padding: spacing.md });
      expect(s.shadowOpacity).toBeUndefined();
    });

    it("takes its padding from the scale and floats only when raised", async () => {
      await show(<><AppCard padding="lg" testID="l"><AppText>a</AppText></AppCard><AppCard tone="raised" testID="r"><AppText>b</AppText></AppCard><AppCard tone="outlined" testID="o"><AppText>c</AppText></AppCard></>, scheme);
      expect(flat(screen.getByTestId("l")).padding).toBe(spacing.lg);
      expect(flat(screen.getByTestId("r")).shadowOpacity).toBeGreaterThan(0);
      expect(flat(screen.getByTestId("r")).backgroundColor).toBe(c.surfaceContainer);
      expect(flat(screen.getByTestId("o")).backgroundColor).toBe(c.surface);
    });
  });

  describe("AppCard for a stated item", () => {
    it("draws its edge in the status colour, a thicker start edge for one that waits, and carries a group name", async () => {
      await show(<><AppCard status="error" testID="e"><View /></AppCard><AppCard status="warning" label="Bash asks" testID="w"><View /></AppCard></>, scheme);
      expect(flat(screen.getByTestId("e"))).toMatchObject({ borderColor: c.error, borderWidth: 1, backgroundColor: c.surfaceContainerLow });
      expect(flat(screen.getByTestId("w"))).toMatchObject({ borderColor: c.warning, borderStartWidth: 4 });
      expect(screen.getByTestId("w").props).toMatchObject({ role: "group", accessibilityLabel: "Bash asks" });
    });

    it("clips its own edge-to-edge parts without padding, and spaces its children from the scale", async () => {
      await show(<><AppCard padding="none" testID="n"><View /></AppCard><AppCard gap="sm" testID="g"><View /></AppCard></>, scheme);
      expect(flat(screen.getByTestId("n"))).toMatchObject({ padding: 0, overflow: "hidden" });
      expect(flat(screen.getByTestId("g")).gap).toBe(spacing.sm);
    });
  });

  describe("AppListRow", () => {
    it("is at least 30 px with a title and a quieter second line", async () => {
      await show(<AppListRow title="Row" subtitle="path" testID="row" />, scheme);
      expect(screen.getByText("Row")).toBeTruthy();
      expect(screen.getByText("path")).toBeTruthy();
      expect(flat(screen.getByTestId("row").children[0] as never).minHeight).toBeGreaterThanOrEqual(30);
    });

    it("presses and marks the selected row with primaryContainer", async () => {
      const onPress = jest.fn();
      await show(<AppListRow title="Row" selected onPress={onPress} testID="row" />, scheme);
      await act(async () => fireEvent.press(screen.getByTestId("row")));
      expect(onPress).toHaveBeenCalledTimes(1);
      expect(screen.getByTestId("row")).toBeSelected();
      expect(flat(screen.getByTestId("row").children[0] as never).backgroundColor).toBe(c.primaryContainer);
    });

    it("keeps the level cue in place whatever the title length, and truncates the title", async () => {
      const long = "a very long worktree name ".repeat(10);
      await show(<><AppListRow title="x" level={2} testID="short" /><AppListRow title={long} level={2} truncate="middle" testID="long" /><AppListRow title="x" testID="flush" /></>, scheme);
      expect(flat(screen.getByTestId("short-guide")).start).toBe(flat(screen.getByTestId("long-guide")).start);
      expect(screen.queryByTestId("flush-guide")).toBeNull();
      const title = screen.getByText(long);
      expect(title.props.numberOfLines).toBe(1);
      expect(title.props.ellipsizeMode).toBe("middle");
    });
  });

  describe("AppBanner", () => {
    it("is an alert for an error and a polite live region for the others", async () => {
      await show(<><AppBanner tone="error" text="Failed" testID="e" /><AppBanner tone="info" text="FYI" testID="i" /></>, scheme);
      expect(screen.getByRole("alert")).toHaveTextContent("Failed");
      expect(within(screen.getByTestId("e")).getByRole("alert").props.accessibilityLiveRegion).toBe("polite");
      expect(within(screen.getByTestId("i")).queryByRole("alert")).toBeNull();
      expect(screen.getByText("FYI").parent!.props).toMatchObject({ accessible: true, accessibilityLiveRegion: "polite" });
    });

    // #3071: a screen reader reaches the action only when no element around it groups its content.
    it("leaves its action outside the announced message, with a 40 px target", async () => {
      await show(<AppBanner tone="error" text="Failed" action={{ label: "Retry", onPress: jest.fn() }} testID="b" />, scheme);
      const button = screen.getByRole("button", { name: "Retry" });
      for (let n = button.parent; n; n = n.parent) expect(n.props.accessible).not.toBe(true);
      expect(within(screen.getByRole("alert")).queryByRole("button")).toBeNull();
      expect(flat(button).minHeight).toBe(40);
    });

    it("fills with the status container and rounds with shape.medium", async () => {
      await show(<><AppBanner tone="error" text="a" testID="e" /><AppBanner tone="warning" text="b" testID="w" /><AppBanner tone="success" text="c" testID="s" /></>, scheme);
      expect(flat(screen.getByTestId("e"))).toMatchObject({ backgroundColor: c.errorContainer, borderRadius: shape.medium });
      expect(flat(screen.getByTestId("w")).backgroundColor).toBe(c.warningContainer);
      expect(flat(screen.getByTestId("s")).backgroundColor).toBe(c.successContainer);
    });

    it("runs its one action", async () => {
      const onPress = jest.fn();
      await show(<AppBanner tone="error" text="Failed" action={{ label: "Retry", onPress }} testID="b" />, scheme);
      await act(async () => fireEvent.press(screen.getByRole("button", { name: "Retry" })));
      expect(onPress).toHaveBeenCalledTimes(1);
    });
  });

  describe("AppDialog", () => {
    it("draws with shape.large and spacing.lg padding, and a titleLarge title", async () => {
      await show(<AppDialog visible onDismiss={jest.fn()} title="Title" testID="dlg"><AppText>body</AppText></AppDialog>, scheme);
      expect(styleOf(screen.getByText("Title"), "borderRadius")).toBe(shape.large);
      expect(styleOf(screen.getByText("Title"), "padding")).toBe(spacing.lg);
      expect(flat(screen.getByText("Title")).fontSize).toBe(typeScale.titleLarge.size);
    });

    it("is at most 900 px wide when wide", async () => {
      await show(<AppDialog visible size="wide" onDismiss={jest.fn()} testID="d" title="Wide"><AppText>b</AppText></AppDialog>, scheme);
      expect(JSON.stringify(screen.toJSON())).toContain('"maxWidth":900');
    });
  });

  // #3109 (FR-008, R-STATE-2, R-STATE-3, R-MOTION-3).
  describe("AppLoading", () => {
    it("is a named progress bar in a polite live region, its words muted, moving", async () => {
      jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(false);
      await show(<AppLoading label="Loading Users…" testID="l" />, scheme);
      expect(screen.getByRole("progressbar", { name: "Loading Users…" }).props.testID).toBe("l");
      expect(screen.getByTestId("l-live").props.accessibilityLiveRegion).toBe("polite");
      expect(flat(screen.getByText("Loading Users…", { includeHiddenElements: true })).color).toBe(c.onSurfaceVariant);
      expect(screen.queryByTestId("l-still", { includeHiddenElements: true })).toBeNull();
    });

    it("stands still with reduced motion", async () => {
      jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
      await show(<AppLoading label="Loading Users…" testID="l" />, scheme);
      expect(screen.getByTestId("l-still", { includeHiddenElements: true })).toBeTruthy();
      expect(screen.getByRole("progressbar", { name: "Loading Users…" })).toBeTruthy();
    });
  });

  describe("ReadNote", () => {
    const read = (value: unknown, failure: "error.timeout" | null, loading: boolean) => (
      <IntlProvider>
        <ReadNote read={{ value, failure, loading }} name="Users" testID="r" />
      </IntlProvider>
    );

    it("shows the indicator before the first answer, also when a failed read is asked again", async () => {
      await show(<>{read(undefined, null, true)}{read(undefined, "error.timeout", true)}</>, scheme);
      expect(screen.getAllByRole("progressbar", { name: "Loading Users…" })).toHaveLength(2);
      expect(screen.queryByRole("alert")).toBeNull();
    });

    it("shows the reason in an error banner, also over a value that could not be read again", async () => {
      await show(<>{read(undefined, "error.timeout", false)}{read([], "error.timeout", true)}</>, scheme);
      for (const alert of screen.getAllByRole("alert")) expect(alert).toHaveTextContent(/^Users unavailable: .+/);
      for (const banner of screen.getAllByTestId("r-failed")) expect(flat(banner).backgroundColor).toBe(c.errorContainer);
      expect(screen.getAllByTestId("r-failed")).toHaveLength(2);
      expect(screen.queryByRole("progressbar")).toBeNull();
    });

    it("offers to ask again only where it is given how, and not while it is asked", async () => {
      const onRetry = jest.fn();
      const note = (loading: boolean, retry?: () => void) => (
        <IntlProvider>
          <ReadNote read={{ value: [], failure: "error.timeout", loading }} name="Users" testID="r" onRetry={retry} />
        </IntlProvider>
      );
      await show(<>{note(false)}{note(false, onRetry)}{note(true, onRetry)}</>, scheme);
      const [idle, asking, ...more] = screen.getAllByRole("button", { name: "Retry loading Users" });
      expect(more).toEqual([]);
      expect(asking).toBeDisabled();
      await act(async () => fireEvent.press(idle!));
      expect(onRetry).toHaveBeenCalledTimes(1);
    });

    it("shows nothing once there is a value", async () => {
      await show(<>{read(null, null, false)}{read([], null, true)}</>, scheme);
      expect(screen.queryByTestId(/^r-/)).toBeNull();
    });
  });

  it("gallery: every variant renders together", async () => {
    await show(
      <View>
        {(["primary", "tonal", "text", "destructive"] as const).map((e) => <AppButton key={e} label={e} emphasis={e} onPress={jest.fn()} />)}
        {(["title", "heading", "body", "bodyStrong", "label", "caption", "code", "bodyLarge", "labelMedium"] as const).map((r) => <AppText key={r} role={r}>{`role ${r}`}</AppText>)}
        {(["neutral", "success", "warning", "error"] as const).map((t) => <AppPill key={t} tone={t} label={`pill ${t}`} />)}
        <SwitchRow label="switch" caption="what it does" value={false} onChange={() => {}} />
        <AppText>plain <AppSpan bold>bold</AppSpan></AppText>
        <AppChip label="chip" onPress={jest.fn()} />
        <AppChip label="item" onClose={jest.fn()} closeLabel="Remove item" />
        <AppTextField label="Plain" value="v" onChangeText={jest.fn()} />
        <AppTextField label="Wrong" value="" onChangeText={jest.fn()} error="Needed" />
        <AppCard><AppListRow title="One" subtitle="two" /><AppListRow title="Child" level={1} selected /></AppCard>
        <AppTabs tabs={[{ id: "a", label: "Tab A" }, { id: "b", label: "Tab B" }]} selected="a" onSelect={jest.fn()} label="Tabs" idPrefix="g" />
        <AppTabPanel id="a" idPrefix="g" shown><AppText>panel A</AppText></AppTabPanel>
        <AppTabPanel id="b" idPrefix="g" shown={false}><AppText>panel B</AppText></AppTabPanel>
        <AppLoading label="Loading…" />
        {(["info", "warning", "error", "success"] as const).map((t) => <AppBanner key={t} tone={t} text={`banner ${t}`} testID={`g-${t}`} />)}
      </View>,
      scheme,
    );
    expect(screen.getByText("role code")).toBeTruthy();
    expect(screen.getByText("banner success")).toBeTruthy();
    expect(screen.getByText("panel A")).toBeTruthy();
    expect(screen.queryByText("panel B")).toBeNull();
  });
});

// #3218 T023: a row's menu says why an item cannot be pressed, and sets its last item apart.
describe("OverflowMenu's states (#3218)", () => {
  const press = jest.fn();
  const item = { id: "one", label: "Take back", onPress: press };
  const show = (menu: ReactElement) =>
    render(
      <IntlProvider>
        <PaperProvider theme={buildTheme("light")}>{menu}</PaperProvider>
      </IntlProvider>,
    );
  const open = () => act(async () => fireEvent.press(screen.getByRole("button", { name: "More" })));

  it("shows why an item is disabled, in its name too, and only then", async () => {
    press.mockClear();
    const why = "Empty the prompt first.";
    await show(<OverflowMenu label="More" items={[{ ...item, disabled: true, disabledReason: why }, { id: "two", label: "Edit", onPress: press, disabledReason: "not shown" }]} />);
    await open();
    expect(screen.getByText(/Empty the prompt first\./)).toBeTruthy();
    expect(screen.queryByText(/not shown/)).toBeNull();
    expect(screen.getByRole("menuitem", { name: `Take back — ${why}` })).toBeDisabled();
    await act(async () => fireEvent.press(screen.getByTestId("one")));
    expect(press).not.toHaveBeenCalled();
  });

  it("draws a line above an item with a divider", async () => {
    await show(<OverflowMenu label="More" items={[item, { id: "two", label: "Interrupt", onPress: press, divider: true }]} />);
    await open();
    expect(screen.queryByTestId("one-divider", { includeHiddenElements: true })).toBeNull();
    const line = StyleSheet.flatten(screen.getByTestId("two-divider", { includeHiddenElements: true }).props.style);
    expect(line).toMatchObject({ height: 1, backgroundColor: buildTheme("light").colors.outlineVariant });
  });

  it("does not open while it is disabled", async () => {
    await show(<OverflowMenu label="More" items={[item]} disabled />);
    expect(screen.getByRole("button", { name: "More" })).toBeDisabled();
    await open();
    expect(screen.queryByTestId("one")).toBeNull();
  });

  it("closes when it is disabled, and stays closed when it is enabled again", async () => {
    const menu = (disabled: boolean) => (
      <IntlProvider>
        <PaperProvider theme={buildTheme("light")}>
          <OverflowMenu label="More" items={[item]} disabled={disabled} />
        </PaperProvider>
      </IntlProvider>
    );
    const before = depth();
    const shown = await render(menu(false));
    await open();
    expect(screen.getByTestId("one")).toBeTruthy();
    expect(depth()).toBe(before + 1);
    await act(async () => shown.rerender(menu(true)));
    expect(depth()).toBe(before);
    await act(async () => shown.rerender(menu(false)));
    expect(screen.queryByTestId("one")).toBeNull();
  });
});
