// The top bar, filled by the shown screen (3069 FR-001 to FR-012): a way back, the path and name, the
// state in words, the views or filters, the screen's figures, details and menu, then Settings and account.
// It alone reads the slot (barSlot.tsx). What it gives up when room runs out comes from measured widths
// only (barFit.ts); each piece's width is cached under its wording, so a dropped one is still known, and a
// wording not measured yet counts as wide as that piece last was.
import React, { useRef, useState } from "react";
import { Pressable, View, type LayoutChangeEvent } from "react-native";
import { Badge, SegmentedButtons, useTheme } from "react-native-paper";
import { useT } from "../../../i18n/IntlProvider";
import { useFocusRing } from "../../../platform/focusRing";
import { useLayout } from "../../../theme/layout";
import { shape, spacing } from "../../../theme/tokens.generated";
import { AppChip, AppMenu, AppPopover, AppText, StateMark } from "../../../ui";
import { AppIcon } from "../../../ui/AppIcon";
import { Tooltip } from "../../../ui/Tooltip";
import { BACK_ICON, ICON_TARGET, IconAction, TOUCH_TARGET } from "../../../ui/IconAction";
import { OverflowMenu, type OverflowMenuItem } from "../../../ui/OverflowMenu";
import { useMenuOverlay } from "../../../ui/useMenuOverlay";
import { barFit, type BarFit } from "./barFit";
import { menuGroups, useBar, type BarCrumb, type BarViews } from "./barSlot";
import { TopAppBar, type TopAppBarProps } from "./TopAppBar";

export interface ContextBarProps extends Pick<TopAppBarProps, "navigation" | "title" | "home" | "scrolled"> {
  /** The drawer's width while it shows beside the content: the screen's name starts where the content does. */
  leadWidth?: number;
  onSettings(): void;
  onSignOut(): void;
}

export function ContextBar({ leadWidth, onSettings, onSignOut, ...app }: ContextBarProps) {
  const t = useT();
  const { colors } = useTheme();
  const { width, wide } = useLayout();
  const [widths, setWidths] = useState<Record<string, number>>({});
  const bar = useBar();
  // The same piece of the same subject, whatever it says.
  const last = (key: string) => `~${bar.subject ?? ""}:${key.slice(0, key.indexOf(":"))}`;
  const same = (a: number | undefined, b: number) => a !== undefined && Math.abs(a - b) < 0.5;
  const set = (key: string, value: number) => setWidths((w) => (same(w[key], value) && same(w[last(key)], value) ? w : { ...w, [key]: value, [last(key)]: value }));
  const measure = (key: string) => (e: LayoutChangeEvent) => set(key, e.nativeEvent.layout.width);

  const { identity, state, views, needs, side, figures, back } = bar;
  const path = identity?.path ?? [];
  const keys = {
    title: `title:${identity?.title ?? ""}`,
    name: `name:${app.title}`,
    lead: `lead:${path.map((c) => c.label).join("/")}`,
    state: `state:${state?.label ?? ""}`,
    notes: `notes:${wide}:${bar.notes?.map((n) => n.text).join() ?? ""}`,
    views: `views:${views?.options.map((o) => `${o.label} ${o.count ?? ""}`).join() ?? ""}`,
    needs: `needs:${needs?.count ?? ""}`,
    figures: `figures:${figures ?? ""}`,
  };
  const at = (key: string) => widths[key] ?? widths[last(key)] ?? 0;
  const tabs = views?.kind === "tabs" ? views : undefined;
  const filters = views?.kind === "filters" ? views : undefined;
  const globalsAsButtons = 2 * ICON_TARGET;
  // The parts that are never given up, each with its gap.
  const always = [
    back ? ICON_TARGET : 0,
    identity ? spacing.sm : 0,
    state ? at(keys.state) : 0,
    bar.notes?.length ? at(keys.notes) : 0,
    needs ? at(keys.needs) : 0,
    bar.details.length ? ICON_TARGET : 0,
    side ? ICON_TARGET : 0,
    bar.menu.length ? ICON_TARGET : 0,
  ].filter((w) => w > 0);
  const nav = ICON_TARGET + spacing.xs;
  // The mark and its padding beside the name.
  const mark = ICON_TARGET;
  const pieces = {
    fixed: 2 * spacing.xs + nav + mark + always.reduce((a, w) => a + w + spacing.sm, 0),
    title: at(keys.title),
    productName: at(keys.name),
    figures: figures ? at(keys.figures) + spacing.sm : 0,
    globals: globalsAsButtons,
    globalsKeep: bar.menu.length ? 0 : ICON_TARGET,
    lead: path.length ? at(keys.lead) + spacing.sm : 0,
    leadKeep: path.length && !bar.details.length ? ICON_TARGET : 0,
    needsWord: needs ? Math.max(0, at(keys.needs) - ICON_TARGET) : 0,
    views: (wide && tabs) || filters ? at(keys.views) + spacing.sm : 0,
  };
  // A phone keeps the tabs in the menu and the filters in one control.
  const fit: BarFit = wide ? barFit(width, pieces) : { productName: false, figures: false, globals: false, lead: false, needsWord: false, viewsCollapsed: true };
  const shownViews = filters ?? (wide ? tabs : undefined);
  // Where there is room left, the screen's name starts at the content pane's edge.
  const used = pieces.fixed + pieces.title + pieces.views + (fit.productName ? pieces.productName : 0) + (fit.figures ? pieces.figures : 0) + (fit.globals ? pieces.globals : pieces.globalsKeep) + (fit.lead ? pieces.lead : pieces.leadKeep);
  const homeMin = wide && leadWidth ? leadWidth - nav - spacing.xs : 0;
  const homeHas = mark + (fit.productName ? pieces.productName : 0);
  const aligned = homeMin > homeHas && used + homeMin - homeHas <= width ? homeMin : undefined;

  const globals: OverflowMenuItem[] = fit.globals
    ? []
    : [
        { id: "settings-open", label: t("settings.open"), icon: "cog-outline", onPress: onSettings },
        { id: "sign-out", label: t("shell.signOut"), icon: "logout", onPress: onSignOut },
      ];
  // A dropped path is still said, in the details, and its links are in the menu.
  const dropped = fit.lead ? [] : path;
  const pathItems: OverflowMenuItem[] = dropped.flatMap((c) => (c.onPress ? [{ id: c.testID, label: c.menuLabel ?? c.label, icon: c.icon ?? "arrow-up-left", onPress: c.onPress }] : []));
  const items = menuGroups(pathItems, bar.menu, globals);
  const details = dropped.length
    ? [
        <AppText key="path" role="caption" tone="muted" testID="bar-path">
          {dropped.map((c) => c.label).join(" › ")}
        </AppText>,
        ...bar.details,
      ]
    : bar.details;
  const titleRef = useRef<React.ComponentRef<typeof View>>(null);
  // The name's own width, also while the layout cuts it.
  const measureTitle = (e: LayoutChangeEvent) => {
    const node = titleRef.current as unknown as { querySelector?(s: string): { scrollWidth: number; clientWidth: number } | null } | null;
    const text = node?.querySelector?.(`[data-testid="${identity?.titleTestID}"]`);
    set(keys.title, text ? Math.max(text.scrollWidth, text.clientWidth) : e.nativeEvent.layout.width);
  };
  const fixedPiece = { flexShrink: 0 } as const;

  return (
    <TopAppBar {...app} showTitle={fit.productName} homeWidth={aligned} onTitleWidth={(w) => set(keys.name, w)}>
      {/* A phone's targets carry their own padding, and 320 px has no room for gaps between them. */}
      <View testID="context-bar" style={{ flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: wide ? spacing.sm : 0 }}>
        {back ? <IconAction icon={BACK_ICON} mirrored label={back.label} onPress={back.onPress} testID={back.testID} /> : null}
        {identity ? (
          <View
            testID={path.length ? "breadcrumb" : undefined}
            {...(path.length ? { role: "navigation" as const, accessibilityLabel: identity.pathLabel } : {})}
            style={{ flexShrink: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: spacing.xs }}
          >
            {fit.lead && path.length ? (
              <View key={keys.lead} onLayout={measure(keys.lead)} style={{ flexShrink: 0, flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
                {path.map((crumb) => (
                  <React.Fragment key={crumb.testID}>
                    <Crumb {...crumb} />
                    <View aria-hidden>
                      <AppText role="label" tone="muted">
                        ›
                      </AppText>
                    </View>
                  </React.Fragment>
                ))}
              </View>
            ) : null}
            <View key={keys.title} ref={titleRef} onLayout={measureTitle} style={{ flexShrink: 1, minWidth: 0 }}>
              <Tooltip title={identity.title}>
                <Pressable accessible={false} focusable={false}>
                  <AppText testID={identity.titleTestID} role="heading" numberOfLines={1}>
                    {identity.title}
                  </AppText>
                </Pressable>
              </Tooltip>
            </View>
          </View>
        ) : null}
        {state ? (
          // The announced node stays as the words change; the measured one inside it is new with them.
          <View style={[fixedPiece, wide ? null : { marginStart: spacing.xs }]} {...(state.live ? { role: "status" as const, accessible: true } : {})}>
            <View key={`${keys.state}:${wide}`} onLayout={measure(keys.state)}>
              <StateMark testID={state.testID} textTestID={bar.stateTestID ?? "bar-state"} glyph={state.glyph} tone={state.tone} label={state.label} {...(state.pulse ? { pulse: true } : {})} glyphOnly={!wide} />
            </View>
          </View>
        ) : null}
        {bar.notes?.length ? (
          <View key={keys.notes} onLayout={measure(keys.notes)} style={{ flexShrink: 0, flexDirection: "row", gap: spacing.sm, ...(wide ? {} : { marginStart: spacing.xs }) }}>
            {bar.notes.map((note) => (
              <Tooltip key={note.testID} title={note.label ?? note.text}>
                <Pressable accessible={false} focusable={false}>
                  {wide ? (
                    <AppText testID={note.testID} role="caption" tone={note.tone} {...(note.label ? { accessibilityLabel: note.label } : {})}>
                      {note.text}
                    </AppText>
                  ) : (
                    <View testID={note.testID} accessible role="img" accessibilityLabel={note.label ?? note.text}>
                      <AppIcon name={note.icon} size={20} color={note.tone === "danger" ? colors.error : colors.onSurfaceVariant} />
                    </View>
                  )}
                </Pressable>
              </Tooltip>
            ))}
          </View>
        ) : null}
        {shownViews ? (
          fit.viewsCollapsed ? (
            <ViewControl views={shownViews} />
          ) : (
            <View
              key={keys.views}
              onLayout={measure(keys.views)}
              style={[fixedPiece, filters ? { flexDirection: "row", alignItems: "center", gap: spacing.xs } : null]}
              {...(filters ? { testID: "session-filters", role: "group" as const } : {})}
            >
              {filters ? (
                filters.options.map((o) => <AppChip key={o.id} testID={o.testID} label={optionLabel(o)} selected={o.id === filters.value} onPress={() => filters.onChange(o.id)} />)
              ) : (
                <Tabs views={shownViews} />
              )}
            </View>
          )
        ) : null}
        <View style={{ flex: 1 }} />
        {needs ? (
          <Pressable
            key={keys.needs}
            // Always listening: the web observes only what had a handler when it was mounted.
            onLayout={(e) => (fit.needsWord ? measure(keys.needs)(e) : undefined)}
            testID="desk-needs-badge"
            accessibilityRole="button"
            accessibilityLabel={needs.label}
            onPress={needs.onPress}
            // A phone's count is the narrowest touch target (R-DENS-1): at 320 px the view's title has that much more.
            style={{ flexShrink: 0, minWidth: wide ? ICON_TARGET : TOUCH_TARGET, minHeight: ICON_TARGET, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: spacing.xs }}
          >
            {fit.needsWord ? (
              <AppText role="caption" tone="muted">
                {t("coordinator.page.needsYou")}
              </AppText>
            ) : null}
            <Badge style={{ alignSelf: "center" }}>{needs.count}</Badge>
          </Pressable>
        ) : null}
        {figures && fit.figures ? (
          <View key={keys.figures} onLayout={measure(keys.figures)} style={fixedPiece}>
            <AppText testID="bar-figures" role="caption" tone="muted" numberOfLines={1}>
              {figures}
            </AppText>
          </View>
        ) : null}
        <View style={{ flexShrink: 0, flexDirection: "row", alignItems: "center" }}>
          {details.length ? (
            <AppPopover
              testID="bar-details-panel"
              label={t("bar.details")}
              subject={bar.subject}
              anchor={({ ref, open, expanded }) => <IconAction ref={ref} icon="information-outline" label={t("bar.details")} onPress={open} expanded={expanded} testID="bar-details" />}
            >
              {details}
            </AppPopover>
          ) : null}
          {side ? <IconAction icon="dock-right" label={side.label} onPress={side.onPress} testID="desk-side-toggle" /> : null}
          {items.length ? (
            <OverflowMenu key={bar.subject ?? ""} label={bar.menuLabel ?? t("bar.more")} items={items} testID={bar.menuTestID ?? (bar.menu.length ? "session-menu" : "bar-menu")} />
          ) : null}
        </View>
      </View>
      {fit.globals ? (
        <>
          <IconAction icon="cog-outline" label={t("settings.open")} onPress={onSettings} testID="settings-open" />
          <OverflowMenu icon="account-circle-outline" label={t("shell.account")} testID="account-menu" items={[{ id: "sign-out", label: t("shell.signOut"), icon: "logout", onPress: onSignOut }]} />
        </>
      ) : null}
    </TopAppBar>
  );
}

const optionLabel = (o: { label: string; count?: number }) => (o.count === undefined ? o.label : `${o.label} ${o.count}`);

/** A view switch at its content's width. */
function Tabs({ views }: { views: BarViews }) {
  const { colors } = useTheme();
  return (
    <SegmentedButtons
      // The chosen one is filled as a chosen chip is (R-CHIP-1).
      theme={{ colors: { secondaryContainer: colors.primaryContainer, onSecondaryContainer: colors.onPrimaryContainer } }}
      density="small"
      value={views.value}
      onValueChange={views.onChange}
      buttons={views.options.map((o) => ({ value: o.id, label: optionLabel(o), testID: o.testID, style: { flexGrow: 0, flexBasis: "auto", minWidth: 0 } }))}
    />
  );
}

/** The views or filters as one control: the chosen one, which opens all of them. */
function ViewControl({ views }: { views: BarViews }) {
  const { open, setOpen, anchorRef } = useMenuOverlay<React.ComponentRef<typeof View>>();
  const t = useT();
  const chosen = views.options.find((o) => o.id === views.value);
  const chip = <AppChip ref={anchorRef} testID={views.kind === "filters" ? "session-filter" : "bar-views"} label={chosen ? optionLabel(chosen) : (views.elsewhere ?? t("bar.views"))} {...(views.collapsedLabel ? { accessibilityLabel: views.collapsedLabel } : {})} expanded={open} onPress={() => setOpen(true)} />;
  if (!open) return chip;
  return (
    <AppMenu
      anchor={chip}
      onDismiss={() => setOpen(false)}
      items={views.options.map((o) => ({
        key: o.id,
        testID: o.testID,
        label: optionLabel(o),
        selected: o.id === views.value,
        checked: o.id === views.value,
        onPress: () => {
          setOpen(false);
          views.onChange(o.id);
        },
      }))}
    />
  );
}

/** A part of the path: a link where it opens something. */
function Crumb({ label, onPress, testID }: BarCrumb) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const text = (
    <AppText testID={onPress ? undefined : testID} role="label" tone={onPress ? "accent" : "muted"} numberOfLines={1}>
      {label}
    </AppText>
  );
  if (!onPress) return text;
  return (
    <Pressable testID={testID} accessibilityRole="link" accessibilityLabel={label} onPress={onPress} onFocus={ring.onFocus} onBlur={ring.onBlur} style={[{ borderRadius: shape.small }, ring.style]}>
      {text}
    </Pressable>
  );
}
