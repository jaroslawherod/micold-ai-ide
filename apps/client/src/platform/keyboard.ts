// The platform's command modifier (2174 FR-028): Cmd on macOS, Ctrl elsewhere. The browser says which
// once (`userAgentData.platform` where it has it, else `navigator.platform`); the answer is kept.
type UaNavigator = Navigator & { userAgentData?: { platform?: string } };

let mac: boolean | undefined;

function detect(): boolean {
  if (typeof navigator === "undefined") return false;
  const nav = navigator as UaNavigator;
  const platform = nav.userAgentData?.platform || nav.platform || "";
  return /^mac/i.test(platform);
}

/** Whether the client runs on macOS. */
export function isMac(): boolean {
  mac ??= detect();
  return mac;
}

/** The modifier key's name as a shortcut hint shows it: "Cmd" on macOS, "Ctrl" elsewhere. */
export function modKeyLabel(): string {
  return isMac() ? "Cmd" : "Ctrl";
}
