/** @jest-environment jsdom */
// #3049: chips and filled buttons show hover; so do text buttons (#3454). On the DOM, because hover is react-native-web's and
// Paper's web TouchableRipple puts its own hover fill under the caller's style.
import { act, createElement, type ReactElement } from "react";
import { createRoot } from "react-dom/client";
import { PaperProvider } from "react-native-paper";
import { buildTheme } from "../../src/theme/buildTheme";
import { AppButton } from "../../src/ui/AppButton";
import { AppChip } from "../../src/ui/AppChip";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const noop = () => undefined;
type Control = (disabled: boolean) => ReactElement;
const controls: [string, Control][] = [
  ...(["primary", "tonal", "destructive"] as const).map((emphasis): [string, Control] => [`${emphasis} button`, (disabled) => createElement(AppButton, { label: "Go", emphasis, disabled, onPress: noop, testID: "c" })]),
  ["selected button", (disabled) => createElement(AppButton, { label: "Go", emphasis: "tonal", selected: true, disabled, onPress: noop, testID: "c" })],
  ["text button", (disabled) => createElement(AppButton, { label: "Go", disabled, onPress: noop, testID: "c" })],
  ["selected text button", (disabled) => createElement(AppButton, { label: "Go", selected: true, disabled, onPress: noop, testID: "c" })],
  ["chip", (disabled) => createElement(AppChip, { label: "Model", disabled, onPress: noop, testID: "c" })],
  ["open chip", (disabled) => createElement(AppChip, { label: "Model", expanded: true, disabled, onPress: noop, testID: "c" })],
];

/** The control's fill before and while the pointer is on it. */
async function fills(scheme: "light" | "dark", ui: ReactElement) {
  const host = document.body.appendChild(document.createElement("div"));
  const root = createRoot(host);
  await act(async () => root.render(createElement(PaperProvider, { theme: buildTheme(scheme), children: ui })));
  const el = host.querySelector<HTMLElement>('[data-testid="c"]')!;
  const fill = () => getComputedStyle(el).backgroundColor;
  const rest = fill();
  // react-native-web hears `mouseenter` where there is no PointerEvent, as in jsdom.
  await act(async () => void el.dispatchEvent(new MouseEvent("mouseenter")));
  const hovered = fill();
  await act(async () => root.unmount());
  host.remove();
  return { rest, hovered };
}

describe.each(["light", "dark"] as const)("hover (%s)", (scheme) => {
  it.each(controls)("changes the fill of a %s", async (_name, control) => {
    const { rest, hovered } = await fills(scheme, control(false));
    expect(rest).toMatch(/^rgb/);
    expect(hovered).toMatch(/^rgb/);
    expect(hovered).not.toBe(rest);
  });

  it.each(controls)("leaves a disabled %s alone", async (_name, control) => {
    const { rest, hovered } = await fills(scheme, control(true));
    expect(hovered).toBe(rest);
  });
});
