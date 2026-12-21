# Contract: composer choice chips (#2344 FR-001, FR-002, FR-003, FR-005, FR-007, FR-008)

Amends [specs/2296-structured-paperclip/contracts/client-ui.md](../../2296-structured-paperclip/contracts/client-ui.md)
for the composer's mode and effort chips; everything else there stands.

## Layout

```text
[+] ( prompt pill ......................... [clip] [/] [expand] ) (Send)
[Model: Default] [Effort: High] [Mode: Auto]                 hint / disconnected
```

- The row is `composer-actions`, under `composer-bar`, always mounted. It shows, always and in this
  order, `model-chip`, `effort-chip`, `mode-chip`, left-aligned, then the existing spacer, send-key
  hint and disconnected note. `flexWrap: "wrap"`: at 360 px the chips wrap onto further lines and
  never overflow or clip the input.
- Each chip is the shared `ChoiceChip` (compact Paper Chip opening a Menu); no new widget.
- Styling cue (user input, 2026-12-10): take the look of Orca's prompt input for chip spacing and
  alignment where a reference to it is available, within the existing theme tokens and
  `ChoiceChip`. The placement above is decided and does not change. No Orca reference is in the
  repository; without one, the existing `ChoiceChip` look stands.
- The "+" menu (`composer-menu`) lists `composer-menu-attach`, `composer-menu-commands`,
  `composer-menu-expand` only. `composer-menu-mode` and `composer-menu-effort` are removed.

## Model chip

| Aspect | Value |
|---|---|
| testID | `model-chip`; options `model-chip-<value>` (`ChoiceChip` convention) |
| Label / accessible name | `model.current`: "Model: {model}" |
| Options | Default, Sonnet, Opus, Haiku, plus the row's current name when it is none of those (shown as is) |
| Current | `session.model ?? "default"`, marked `selected` |
| Pick | `orchestrator.setModel(ref, value === "default" ? null : value)`; the label changes only when the row upserts |
| Disabled | while the composer is not enabled (disconnected or closed stream), and while its own request runs |
| Refusal | `alert` under the row: "The model was not changed." and the translated reason; cleared by the next pick or a change of `session.model` from elsewhere |

## Effort and mode chips

Unchanged behaviour (FR-007): same options, labels, `effort-chip` / `mode-chip` testIDs, Bypass
confirmation, Auto-unavailable re-pick, refusal messages and disabled rule. Only their mount
changes: always shown, not toggled from the menu.

## Catalog keys (en, pl; pseudo derives)

`model.current`, `model.default`, `model.sonnet`, `model.opus`, `model.haiku`, `model.failed`,
`refusal.invalidModel`. Removed: `composer.menuMode`, `composer.menuEffort` (when no other use
remains).
