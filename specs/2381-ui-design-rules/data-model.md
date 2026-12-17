# Data model: UI design rules

No runtime data. These are the epic's artifacts and their relations.

| Entity | Fields | Source of truth | Consumers |
|---|---|---|---|
| Design rules doc | scales (spacing, type roles, radii, elevation), color roles, density, motion, per-component rules | `docs/development/ui-design-rules.md` | `ui-design`, `ui-review`, contributors |
| Token layer | `colors`, `typeScale`, `shape`, `spacing`, `elevation`, `motion` | `crates/micold-core/src/tokens/` (Rust) -> `tokens.generated.ts` | theme, primitives, lint rules (scale values) |
| Primitive | name, typed props, emphasis or role, theme awareness | `apps/client/src/components/ui/` | screens, lint allow-path |
| Suppression entry | file, rule id, count | `apps/client/eslint-suppressions.json` | ESLint; only shrinks; absent at M6 |
| Key screen | name, query/seed, steps, variants | `apps/client/e2e/visual/screens.ts` (from `audit/capture.mjs`) | visual and geometry specs |
| Variant | scheme (light, dark) x width (1280x800, 390x800), reduced motion | the same file | both specs |
| Baseline | PNG set per screen, variant, engine=chromium; key = merge-base SHA + Playwright version | Actions cache (never the repo) | `client-visual` job |
| Visual-update label | `visual-update` on a PR | GitHub | `client-visual` job, autopilot |
| Skill | `ui-design`, `ui-review`: forked, sonnet, read-only | `.claude/skills/<name>/SKILL.md` | speckit-autopilot plan and verify steps |

Key screens: all 24 states of `audit/capture.mjs` are the starting set; trim to those that differ in structure (drop
duplicates such as `settings-*` sections beyond `appearance`, `projects`, `tokens`) so the four-variant run stays under 100 shots.

Invariants: the suppression count never rises; a baseline exists for every (screen, variant) or the job regenerates it; no PNG
is added to tracked paths by this epic.
