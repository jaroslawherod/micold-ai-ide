# Implementation Plan: [FEATURE]

**Branch**: `[###-feature-name]` | **Date**: [DATE] | **Spec**: [link]

**Input**: Feature specification from `/specs/[###-feature-name]/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow.

## Summary

[Extract from feature spec: primary requirement + technical approach from research]

## Technical Context

<!--
  ACTION REQUIRED: Replace the content in this section with the technical details
  for the project. The structure here is presented in advisory capacity to guide
  the iteration process.
-->

**Language/Version**: [e.g., Python 3.11, Swift 5.9, Rust 1.75 or NEEDS CLARIFICATION]

**Primary Dependencies**: [e.g., FastAPI, UIKit, LLVM or NEEDS CLARIFICATION]

**Storage**: [if applicable, e.g., PostgreSQL, CoreData, files or N/A]

**Testing**: [e.g., pytest, XCTest, cargo test or NEEDS CLARIFICATION]

**Target Platform**: [e.g., Linux server, iOS 15+, WASM or NEEDS CLARIFICATION]

**Project Type**: [e.g., library/cli/web-service/mobile-app/compiler/desktop-app or NEEDS CLARIFICATION]

**Performance Goals**: [domain-specific, e.g., 1000 req/s, 10k lines/sec, 60 fps or NEEDS CLARIFICATION]

**Constraints**: [domain-specific, e.g., <200ms p95, <100MB memory, offline-capable or NEEDS CLARIFICATION]

**Scale/Scope**: [domain-specific, e.g., 10k users, 1M LOC, 50 screens or NEEDS CLARIFICATION]

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

Confirm the plan satisfies each principle (mark each PASS, or record a justified
deviation in Complexity Tracking):

- [ ] **I. Test-First (NON-NEGOTIABLE)**: Every unit of production code is preceded by a failing, reviewed test (Red-Green-Refactor). No code path is planned without covering tests.
- [ ] **II. Multi-Session Support**: New state is scoped per session; sessions stay independently addressable, persisted, restorable, and leak no state into one another.
- [ ] **III. Worktree Integration**: File/VCS operations are worktree-aware; the app owns worktree create/switch/cleanup with no manual git steps required of the user; every session maps to a worktree or to the project root as the sanctioned "Default" location — no other non-worktree location is used.
- [ ] **IV. Kubernetes Runtime, User-Owned Data (NON-NEGOTIABLE)**: Everything runs as Kubernetes pods (the kind stack locally); no other runtime; state lives in the cluster (files on a persistent volume or PostgreSQL); nothing leaves the user's cluster without explicit opt-in.
- [ ] **V. TypeScript + React Native Client, Rust Core**: UI is the one TypeScript + React Native client talking only to the orchestrator API through generated types; core, daemons and orchestrator are Rust; invalid session/worktree states are made unrepresentable via the type system.
- [ ] **VI. Linux Daemons, Web Client Reach**: Daemons and orchestrator run on Linux; the client behaves equivalently on current Chromium, Firefox and Safari; browser-specific code sits behind clear abstractions; CI covers all of them for any change able to affect the build.
- [ ] **VII. Documentation First-Class**: User-facing changes include user-guide docs in the same change; docs are in-repo and verified in CI.
- [ ] **VIII. Reusable UI Component Foundation**: UI is built from shared, reusable primitives; new components are added to (or promoted into) the shared library and reused, not forked as feature-local one-offs; shared components honor theming and browser parity; shared components expose typed props in the React idiom, not free functions with many positional parameters.

## Project Structure

### Documentation (this feature)

```text
specs/[###-feature]/
├── plan.md              # This file (/speckit-plan command output)
├── research.md          # Phase 0 output (/speckit-plan command)
├── data-model.md        # Phase 1 output (/speckit-plan command)
├── quickstart.md        # Phase 1 output (/speckit-plan command)
├── contracts/           # Phase 1 output (/speckit-plan command)
└── tasks.md             # Phase 2 output (/speckit-tasks command - NOT created by /speckit-plan)
```

### Source Code (repository root)
<!--
  ACTION REQUIRED: Replace the placeholder tree below with the concrete layout
  for this feature. Delete unused options and expand the chosen structure with
  real paths (e.g., apps/admin, packages/something). The delivered plan must
  not include Option labels.
-->

```text
# [REMOVE IF UNUSED] Option 1: Single project (DEFAULT)
src/
├── models/
├── services/
├── cli/
└── lib/

tests/
├── contract/
├── integration/
└── unit/

# [REMOVE IF UNUSED] Option 2: Web application (when "frontend" + "backend" detected)
backend/
├── src/
│   ├── models/
│   ├── services/
│   └── api/
└── tests/

frontend/
├── src/
│   ├── components/
│   ├── pages/
│   └── services/
└── tests/

# [REMOVE IF UNUSED] Option 3: Mobile + API (when "iOS/Android" detected)
api/
└── [same as backend above]

ios/ or android/
└── [platform-specific structure: feature modules, UI flows, platform tests]
```

**Structure Decision**: [Document the selected structure and reference the real
directories captured above]

## Complexity Tracking

> **Fill ONLY if Constitution Check has violations that must be justified**

| Violation | Why Needed | Simpler Alternative Rejected Because |
|-----------|------------|-------------------------------------|
| [e.g., 4th project] | [current need] | [why 3 projects insufficient] |
| [e.g., Repository pattern] | [specific problem] | [why direct DB access insufficient] |
