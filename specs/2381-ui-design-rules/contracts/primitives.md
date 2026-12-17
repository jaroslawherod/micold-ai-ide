# Contract: primitives kit (M3)

Location `apps/client/src/components/ui/`, barrel `index.ts`. Wrap `react-native-paper`; typed props; colors from `useTheme()`,
sizes from `tokens.generated.ts`; no color, radius or font override props; `testID` and a11y props pass through. All
user-visible strings come from the caller (i18n lint). Final prop names are fixed by the M3 tests; the shape is:

```ts
type Emphasis = "primary" | "tonal" | "text" | "destructive";
interface AppButtonProps { label: string; onPress(): void; emphasis?: Emphasis /* default "text" */;
  icon?: IconName; disabled?: boolean; loading?: boolean; compact?: boolean /* sidebar */; selected?: boolean /* chip use; sets accessibilityState.selected */; testID?: string; accessibilityLabel?: string }

interface AppTextFieldProps { label: string; value: string; onChangeText(v: string): void; error?: string; helper?: string;
  secure?: boolean; multiline?: boolean; mono?: boolean; disabled?: boolean; testID?: string }

type TextRole = "title" | "heading" | "body" | "bodyStrong" | "label" | "caption" | "code";   // maps to typeScale roles in the rules doc
interface AppTextProps { role?: TextRole /* default "body" */; tone?: "default" | "muted" | "danger" | "accent"; children: ReactNode;
  numberOfLines?: number; selectable?: boolean }

interface AppDialogProps { visible: boolean; onDismiss(): void; busy?: boolean; title?: string; children?: ReactNode;
  actions?: ReactNode; testID?: string;
  style?: StyleProp<ViewStyle> /* layout only; kept in M3 so callers still compile, removed in M5.9 */ }   // behavior unchanged (overlay stack, Escape)

interface AppCardProps { tone?: "surface" | "raised" | "outlined"; padding?: "sm" | "md" | "lg"; children: ReactNode; testID?: string }

interface AppListRowProps { title: string; subtitle?: string; leading?: ReactNode; trailing?: ReactNode; level?: 0 | 1 | 2 | 3 /* tree depth: indent + guide */;
  selected?: boolean; onPress?(): void; truncate?: "end" | "middle"; testID?: string }

interface AppBannerProps { tone: "info" | "warning" | "error" | "success"; text: string; action?: { label: string; onPress(): void };
  testID: string }  // role=alert, polite live region, as NoticeBanner today
```

Rules the tests pin: one `primary` button per dialog or card region is documented in the rules doc, not enforced by code;
`destructive` is allowed only in a dialog action row or a confirmation (rules doc); every primitive renders in light and dark
with theme A radii (6 small, 10 medium, 16 large); `AppListRow` truncates long names without moving the level cues.

Migration: `NoticeBanner`, `ConnectionBanner` (presentation), `SettingsCard`, `ChoiceChip` styling are re-expressed through the kit
in the M5 area PR that owns them; M3 only adds the kit and moves `AppDialog`, with no screen changes except imports and the `AppDialog` radius following theme A (28 to 16).

Chips and menus: no separate primitives. A chip is `ChoiceChip` re-expressed on `AppButton` (`tonal`, `compact`, selected state); a menu is `OverflowMenu` and `useMenuOverlay` drawing an `AppCard` (`raised`) of `AppListRow` items. M5.9 sweeps the remaining Paper `Menu` uses.
