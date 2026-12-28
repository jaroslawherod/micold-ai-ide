<!-- Amendment history (Sync Impact Reports): constitution-history.md in this directory. -->

# Micold AI IDE Constitution

Micold AI IDE is an AI-assisted integrated development environment. This
constitution defines the non-negotiable principles and constraints that govern its
design, implementation, and evolution.

## Core Principles

### I. Test-First Development (NON-NEGOTIABLE)

Test-Driven Development is mandatory for all production code. The Red-Green-Refactor
cycle MUST be enforced strictly: a failing test is written and reviewed BEFORE the
implementation that satisfies it.

- Production code MUST NOT be merged without covering tests.
- A test MUST be observed failing (Red) before the corresponding implementation is
  written; implementation proceeds only until the test passes (Green); refactoring
  follows under a green suite.
- No feature is considered "done" until its tests exist, are meaningful, and pass.
- Every bug fix and every milestone MUST ship with an end-to-end test that would have caught
  the defect or proves the delivered behavior through the real path (web client, orchestrator,
  daemon). A fake standing in for a real component (for example a stub `claude` binary) MUST NOT
  hide whether that component is actually present and working.
- A real orchestrator with a real daemon over real sockets, without a cluster, counts as end to end.
  A test on a Kubernetes cluster (kind) is required only when the fault is in Kubernetes behaviour,
  an image or the chart.

Rationale: Tests written after the fact codify existing behavior rather than intended
behavior. Writing and reviewing the failing test first forces the specification of
behavior up front and guarantees every line of production code exists to satisfy a
verified expectation. A cluster test takes minutes and proves nothing more about a fault that lives in the
orchestrator's or the daemon's own code; the same fault caught over real sockets is caught on every
pull request, and the cluster is kept for what only a cluster can show.

### II. Native Multi-Session Support

Sessions are first-class primitives of the application, not an afterthought bolted onto
a single-session core. The application MUST support multiple concurrent sessions that
are fully isolated from one another.

- Each session MUST be independently addressable.
- Each session MUST be persisted and restorable across application and daemon restarts;
  the daemons are stateless, and durable session state is owned by the orchestrator.
- No session may leak state — filesystem, in-memory, or configuration — into another
  session.

Rationale: Developers routinely work across parallel lines of effort. Treating sessions
as core primitives with guaranteed isolation prevents cross-contamination of work and
makes concurrent, interruptible workflows reliable rather than accidental.

### III. Native Worktree Integration

Git worktrees are first-class primitives. The application MUST manage worktree
lifecycle natively. Every session MUST map to either a git worktree or the project's
own root directory — the single, sanctioned non-worktree location, presented to users
as "Default". No session may run in any other unmanaged or arbitrary directory.

- The application MUST create, switch between, and clean up worktrees on the user's
  behalf, without requiring the user to run manual git steps in a terminal.
- All file and version-control operations MUST be worktree-aware, operating against the
  worktree — or, for a Default session, the project root — bound to the active session.
- The project root MAY host session(s) under the "Default" label, alongside its
  worktrees. A Default session MUST NOT create, modify, or remove any git worktree, except
  as the next bullet allows, and MUST NOT be presented or styled as one.
- **Exception — creating, renaming, adopting and deleting a worktree through the application's
  tool server.** A Default session MAY create, rename and delete a worktree, and give a parent to
  one that has none, by calling the application's own agent tool server (the MCP
  `create_worktree`, `rename_worktree`, `delete_worktree` and `adopt_worktree` tools), because
  each call is the application performing the operation on the session's behalf after its own
  checks — and, for deletion and adoption, after the user confirms it in the application. An
  adoption MUST always wait for that confirmation; no setting, role rule or earlier answer
  replaces it. A Default session MUST NOT create, rename, adopt or remove a worktree by any other
  means (a `git worktree` command, a script, a file operation), and MUST NOT modify a worktree in
  any other way.
- This exception is scoped narrowly to the project's own root: it exists solely to let
  a session run directly against the project's current checkout when branch isolation
  is unnecessary or undesired. It does not extend to any other non-worktree directory.

Rationale: Binding each isolated session to its own worktree is what makes true
concurrent, isolated development possible on a shared repository. Owning the worktree
lifecycle inside the application removes an entire class of user error and keeps session
isolation (Principle II) enforceable at the VCS layer for worktree-bound sessions. A
single, explicitly-named exception for the project root — rather than allowing sessions
against arbitrary non-worktree directories — accommodates work that is deliberately not
branch-isolated (quick commands, inspecting the current checkout) without opening the
door to unmanaged, ad hoc session locations. A Default session may ask the application to
create a worktree because that keeps the lifecycle where this principle puts it — inside
the application — while letting a session in the project root hand work off to an isolated
worktree instead of doing it in the shared checkout. The same holds for renaming and
deleting: the tool server keeps the lifecycle inside the application, where the deletion
dialog lets the user approve each removal, so a Default session that hands work to
worktrees can also rename and clean them up without manual steps.

### IV. Kubernetes Runtime, User-Owned Data (NON-NEGOTIABLE)

Kubernetes is the only runtime. The orchestrator and every daemon MUST run as Kubernetes pods,
installed by the project's Helm chart. The local setup is the kind stack on one machine; there
is no other local mode.

- Each daemon MUST run in its own pod. No other runtime MAY be introduced or kept: no host
  process, container sandbox (Docker or Podman), SSH daemon transport, daemon sidecar in the
  orchestrator pod, or loopback mode.
- All application and session state MUST live in storage the user's cluster controls: plain
  files on a persistent volume, or PostgreSQL. The local kind stack MUST NOT require a cloud
  service or a database server outside the cluster.
- Sign-in (GitHub or Google) is configured by the user's install. An API reachable beyond the
  pod's loopback MUST NOT start without it.
- The user owns and controls all data. Nothing is transmitted outside the user's cluster
  without the user's explicit, informed opt-in, beyond the services the user configures (the
  AI CLI's provider, the git host).

Rationale: One runtime is one code path to build, secure and test; the kind stack gives a
single machine the same pods, chart and storage a team cluster runs, so local and shared
installs no longer diverge. A developer's code and working state are sensitive, so they stay in
storage the user's own cluster controls, and any transmission beyond it stays an explicit,
auditable choice rather than a default.

### V. TypeScript + React Native Client, Rust Core

The user interface MUST be one TypeScript + React Native client that talks only to the
orchestrator's API, through generated types. Core logic, daemons and the orchestrator MUST be
implemented in Rust. No other user interface framework may be introduced.

- The client MUST NOT read or write application state except through the orchestrator's API,
  and its API types MUST be generated from the Rust definitions, not hand-written.
- Every user-visible string in the client MUST go through the i18n layer; hard-coded UI text
  is a defect (enforced by lint).
- The design MUST favor Rust's type system and ownership model to make invalid session
  and worktree states unrepresentable, rather than relying on runtime checks alone.

Rationale: One client over one typed API keeps the UI coherent and lets the same client serve
every install, from the local kind stack to a shared cluster, while Rust keeps session and
worktree invariants in the compiler. Generated types turn API drift between the two languages
into build failures.

### VI. Linux Daemons, Web Client Reach

The daemons and the orchestrator MUST run on Linux, as Kubernetes pods (Principle IV). The
client MUST run on current Chromium, Firefox and Safari with feature parity. No supported
browser is a second-class target.

- Every user-facing feature MUST behave equivalently on all three browsers; a feature is
  not "done" until it works on each.
- Core logic MUST remain host-agnostic and MUST NOT branch on the browser or the host
  operating system directly; differences are isolated behind clear abstractions.
- CI MUST build and test the daemons and orchestrator on Linux, and the client on the three
  browser engines, for every change able to affect what is built or tested. A change whose
  every touched path is declared documentation is exempt; the Platform gate below carries
  the definition and the check that enforces it.

Rationale: Linux-only daemons remove two platform ports from a small team's workload, and a
browser client reaches every desktop through one codebase. Confining browser differences to
thin boundaries keeps the core testable once.

### VII. Documentation as a First-Class Citizen

The user guide and documentation are deliverables, not afterthoughts. Documentation ships
with the code that it describes.

- Every user-facing feature MUST ship with corresponding user-guide documentation in the
  same change. A feature is not "done" until its documentation exists.
- Documentation MUST be kept in-repo and versioned alongside the code.
- Documentation MUST be verified in CI (for example: link checks, example correctness,
  and a successful docs build).

Rationale: Documentation written separately from the code drifts out of date and erodes
trust. Requiring docs in the same change, stored and versioned with the code and verified
in CI, keeps them accurate and makes the product usable by definition rather than by luck.

### VIII. Reusable UI Component Foundation

The user interface MUST be built from a shared, reusable component library rather than
per-feature bespoke widgets. Features MUST reuse or extend the shared UI primitives; they
MUST NOT fork one-off copies of a widget that a shared primitive already provides.

- When a needed UI element does not yet exist as a shared primitive, the reusable
  primitive MUST be created in (or promoted to) the shared library and consumed from
  there, rather than embedded privately in a single feature.
- Shared components MUST honor the same guarantees as the rest of the UI: light/dark
  theming (consistent with the client shell) and browser parity
  (Principle VI).
- **Typed props, React idiom (mandatory).** Shared components MUST expose a typed props
  interface in the idiom of React — NOT free/procedural helpers that take many positional
  parameters. Specifically:
  - Each component is a function component with a named, typed props interface; required
    inputs are required props (for example `<IconButton icon onPress />`) and optional
    configuration is optional props (for example `tooltip`, `disabled`, `size`).
  - Composition uses children and render props rather than boolean-flag sprawl, and call sites
    never reach into a component's internals.
  - Theming stays first-class: the active theme is supplied through context or a prop,
    preserving the light/dark theming guarantee above.
- The concrete catalog of components lives in the code and its documentation
  (Principle VII), NOT in this constitution. This principle governs the practice of
  reuse and the shape of component APIs, not a fixed inventory.

Rationale: A shared component foundation keeps the UI coherent, reduces duplicated and
divergent behavior, and makes theming and browser fixes apply once rather than
feature-by-feature. Mandating reuse at the principle level prevents the slow accretion of
inconsistent one-off widgets that is expensive to reconcile later. Requiring typed
props on top of that matches the React idiom (consistency and discoverability), keeps
optional parameters optional, and lets a component gain new configuration without breaking
every call site — which itself removes a common excuse to fork a bespoke widget.

### IX. Standard, Domain-Named Layout

The repository MUST keep each ecosystem's standard layout, and inside it code MUST be grouped by
what the product does, not by technical layer.

- The top level is: the Cargo workspace in `crates/`, the pnpm workspace in `apps/` and
  `packages/`, Helm charts in `deploy/helm/<chart>/`, image build files in `packaging/<image>/`,
  scripts grouped by purpose in `scripts/<purpose>/`, the flow framework in `flow/`, feature
  artifacts in `specs/`, documentation in `docs/`. A script that an image's content hash or an
  agent's settings name by path MAY stay directly in `scripts/`.
- Rust and web client code MUST be grouped by product domain: `sessions`, `workspaces`,
  `coordination`, `review`, `trackers`, `fleet`, `access`, and `platform` for the technical kernel
  every domain uses. A new folder named only after a layer (`db`, `utils`, `helpers`) MUST NOT be
  added. The shared building blocks of Principle VIII are the one exception. Code that predates
  this principle moves under issue #2914; until then a change MAY extend it where it is.
- Every chart and cluster operator the project's own tooling installs into a cluster MUST be
  declared in `deploy/helmfile.yaml.gotmpl`; a script MUST NOT install one with its own `helm` or
  `kubectl apply` command. A test that rebuilds an earlier release's state to prove an upgrade is
  the exception.
- Values for real environments live in `deploy/environments/`. A chart's `ci/` folder holds only
  values that test the chart.

Inside a domain, an operation is one use case. These five rules hold for every operation written or
moved; code that predates them moves one operation at a time, and until then a change MAY extend it
where it is:

1. Entry points only translate. The web socket, the agent tools and the daemon link MUST parse a
   request, call one use case and format the answer, so that a web click and an agent tool call
   share one rule and give the same refusal for the same reason.
2. A use case MUST name only the interfaces it uses, not a wider one that also carries other
   operations.
3. Work that runs over time MUST be a step function in `micold-core`: state and observation in,
   new state and effects out.
4. `platform` MUST NOT import a domain. Only the start-up code (`runtime.rs`) wires domains
   together. CI refuses a new import and keeps today's as its baseline.
5. An interface MUST NOT be added for one caller and one implementation unless a test needs to
   replace it.

Rationale: A reader who knows the ecosystem finds things where they expect them, and a reader who
knows the product finds a feature by its name instead of collecting it from several layers. One
declaration of what a cluster gets keeps the local, test and production-like setups from drifting
apart.

## Technology, Storage & Licensing Constraints

- **Language**: Rust, stable toolchain, managed via `mise`.
- **Client**: TypeScript + React Native, talking only to the orchestrator API through generated
  types. No other user interface framework is permitted.
- **Persistence**: State lives in the cluster: plain files on a persistent volume, or PostgreSQL
  (the chart's own instance or one the user provides). No database outside the user's control may
  be required. Owner/tenant is recorded on records from the start.
- **Distribution**: The project is open source under an OSI-approved license. Every release
  MUST provide Linux builds of the daemons and orchestrator as `ghcr.io/jaroslawherod/micold-*`
  images built from this monorepo, and the web client.
- **Dependencies**: Every dependency MUST be vetted for maintenance health and license
  compatibility before adoption. Prefer minimal, well-maintained crates; justify each
  addition against the principles above. A new or re-pinned dependency MUST use the latest
  stable release from its registry (crates.io, npm) unless a shared transitive dependency
  forces an older one, and that reason is recorded.

## Development Workflow & Quality Gates

- **TDD gate**: CI MUST run the full test suite on every change able to affect what is
  built, linted, packaged, or tested, on Linux (and the client on Chromium, Firefox and
  Safari). Merges are blocked while the suite is red on any of them. This gate operationalizes Principle I.
  - **Exemption — documentation-only changes.** A change whose every touched path is
    declared documentation MAY skip the suite entirely. The declaration is a single list
    in the repository (`.gitattributes`, attribute `micold-docs`), and the exemption holds
    only while nothing under test reads those paths — a condition asserted on every build
    by `crates/micold-core/tests/documentation_is_not_read.rs`, not left to review. Any
    other path — source, manifest, lockfile, toolchain or tool configuration, build or
    helper script, workflow definition, or any file compiled into the binary — is NOT
    documentation, even when only its comments change.
- **Platform gate**: CI MUST build and test the daemons and orchestrator on Linux and the
  client on all three supported browsers, under the same scope and the same documentation-only exemption as the TDD
  gate above. This gate operationalizes Principle VI.
- **Documentation gate**: User-facing changes MUST update the user guide/docs in the same
  pull request, and the docs build MUST pass in CI. This gate operationalizes
  Principle VII.
  - **The enforcer.** The gate is mechanical, not a reviewer's recollection:
    `scripts/checks/check-user-guide-updated.sh` blocks a pull request whose title declares a feature
    and whose diff touches a declared user-facing path without touching the user guide. Both
    sides of that comparison are declarations in the same single list the TDD gate's exemption
    uses (`.gitattributes`, attributes `micold-user-facing` and `micold-user-guide`), so the
    check hard-codes no paths and widening either side is an edit to the declaration rather
    than to the script. Every path the check cannot decide — a missing title, an unresolvable
    ref, no merge base — blocks rather than passes. The escape hatch is the `docs-not-needed`
    label, which records the reviewer's judgement in the pull request instead of leaving it
    unstated.
- **Diff-coverage gate**: CI MUST block a pull request whose changed executable lines in the
  declared scope (`scripts/ci/guardrails-scope.conf`) are under 80% covered. Mutation testing on
  the diff is advisory. This gate strengthens Principle I.
- **Spec-driven workflow**: Every change MUST go through spec-kit (`specs/<feature>/` with
  spec, plan and `tasks.md`), run by `/speckit-autopilot`. A pull request for an issue MUST
  be titled `#<issue>: <issue title>`.
- **Review gate**: Every change MUST be reviewed before merge. Added complexity MUST be
  justified against these principles; unjustified complexity is grounds for rejection.
- **Component-reuse gate**: A change that introduces a duplicate or one-off widget instead
  of reusing or extending a shared UI primitive MUST be rejected in review, unless the
  divergence is explicitly justified and recorded. Additionally, a change that adds or edits
  a shared component using a free-function / many-positional-parameter signature instead of
  typed props in the React idiom (Principle VIII) MUST be rejected in review,
  unless explicitly justified and recorded. This gate operationalizes Principle VIII.
- **Task-size gate**: Every task MUST be small enough for one person to implement in one
  working day, and a task that is not MUST be split before work starts. This applies to
  GitHub issues, spec-kit milestones and `tasks.md` entries alike: a unit of work is sized so
  that one agent session finishes it end to end (roughly 150 tool calls) without carrying its
  context across days. Work that does not fit is decomposed into child tasks, each with its
  own acceptance criteria, worktree and session, in dependency order; state passes between
  them through the ledger, `tasks.md` or a commit, never through a long-lived conversation.
  Review rejects a task that spans more than a day of work unless the reason it cannot be
  split is recorded.
- **Isolation & lifecycle gate**: Session isolation (Principle II), worktree lifecycle,
  and the project-root ("Default") session exception (Principle III), including creating,
  renaming and deleting worktrees through the tool server, MUST be covered by integration
  tests, not unit tests alone.

## Governance

This constitution supersedes all other development practices. Where any other document,
convention, or habit conflicts with it, this constitution prevails.

- **Amendments**: Changes to this constitution require documented rationale, review, and
  approval before taking effect, together with a semantic version bump.
- **Versioning**: This constitution is versioned using semantic versioning.
  - MAJOR: Backward-incompatible governance changes, or the removal or redefinition of a
    principle.
  - MINOR: A new principle or section is added, or existing guidance is materially
    expanded.
  - PATCH: Clarifications, wording, and non-semantic refinements.
- **Open-source contributions**: As an open-source project, all contributions MUST follow
  these principles. The project's license and contribution guidelines are governed here.
- **Compliance**: All pull requests and reviews MUST verify compliance with these
  principles. Complexity that violates a principle MUST be either removed or explicitly
  justified and recorded.

**Version**: 4.5.0 | **Ratified**: 2026-07-13 | **Last Amended**: 2026-12-27
