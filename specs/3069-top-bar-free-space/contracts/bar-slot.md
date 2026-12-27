# Contract: the bar slot (`features/platform/shell/barSlot.tsx`)

```ts
type BarSource = "screen" | "session" | "run";

interface BarPart {
  subject?: string;                    // coordinator or session id; a change closes open panels
  back?: { label: string; testID: string; onPress(): void };
  identity?: { path?: { label: string; testID: string; onPress?(): void }[]; title: string; titleTestID: string };
  state?: { glyph: string; tone: StateTone; label: string };
  views?: { kind: "tabs" | "filters"; value: string; options: { id: string; label: string; count?: number }[]; onChange(id: string): void };
  needs?: { count: number; onPress(): void };
  figures?: string;                    // cost and tool calls
  details?: ReactNode;                 // panel content, plain props only
  menu?: readonly OverflowMenuItem[];  // paste and side by side are items; their dialog stays in SessionContent
  overridesRun?: boolean;              // `state` wins over the run's: a coordinator that is not running, on its own chat
}

useBarPart(source: BarSource, part: BarPart | null): void  // publishes each commit; without a provider it does nothing and warns in development
```

- One provider per `AppShell`. Only `ContextBar` reads it. Publishers are components inside `AppShell`'s children.
- On the desk only `Coordinator` publishes `screen`; `DeskView` and `WorkerTranscript` publish nothing.
- Merge: `back` and `identity`: `screen`'s when it has them, else `session`'s. `SessionContent` inside the desk
  (`inDesk`: the coordinator's chat and a worker's transcript) publishes no `back` or `identity`. `details` = `screen`,
  then `session`, then `run`; `menu` = `session` then `screen`; `state` per `barState()`: `screen`'s when it sets
  `overridesRun`, else `run`'s, else `session`'s, else `screen`'s. While a worker is shown the desk publishes no
  coordinator `details`, `state` or `overridesRun`; the state and details are the worker's.
- A publisher that unmounts leaves nothing behind: a session switch never shows another's figures.
