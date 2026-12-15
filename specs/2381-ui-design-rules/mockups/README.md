# UI layout mockups (#2381, M1)

**Layout is chosen first, theme second.** A layout is structure and information architecture (where the tree, the
conversation, the composer, the details and the settings live). A theme is palette, radii, density and font. They are
separate choices. The user chose **theme A** (warm neutrals, muted green accent, soft radii, relaxed spacing, a bundled UI
font), so every layout below is drawn in theme A, light and dark. The user then chose **L1 Focus**: L2 Workbench and L3
Command-first are not chosen. Chosen: L1 Focus with theme A (recorded on the issue).

Open `index.html` for the three layouts side by side, or `layout-1.html`, `layout-2.html`, `layout-3.html` one by one. Each
shows the same eight screens in light and dark: shell and session overview, transcript with tool cards, composer (menu
open), changes and diff, settings, dialog, empty state, error state. Pink dashed outlines label each region and say what
it is for; they are mockup annotations, not UI. `render.mjs` writes `png/<1|2|3>/` and `png/index.png` (git-ignored, not
committed): `node mockups/build.mjs && node mockups/render.mjs`. Content is sample data.

Every layout answers the user's findings (`../audit.md`, *User findings*): a tree that shows daemon (D), project (P) and
worktree (W) as visibly different levels; one composer control row where Model, Mode, Effort and Attach are the same chip
and there is no `+` menu; labelled regions; Settings across the full width.

| | L1 Focus (chosen) | L2 Workbench (not chosen) | L3 Command-first (not chosen) |
|---|---|---|---|
| Idea | one thing at a time | everything in view | almost no chrome |
| Navigation | slim tree D > P > W > sessions on the left | same tree, plus a breadcrumb on top and a status bar | icon rail plus a switcher (Ctrl+K) for daemon, project, worktree, session; no tree on screen |
| Conversation | centered at a readable width, tool cards folded | middle pane, composer docked under it | full width, tool cards folded |
| Details (changes, files) | right drawer, opens on demand | always-visible context panel with Changes, Files, Details tabs | tabs: Chat, Changes, Files, Settings |
| Settings | full-width page, sections as a three-column card grid | section list, two-column cards, help panel | full-width page, one labelled section per row |
| Dialog | centered modal | slide-over panel, page stays visible | command palette |
| Error | banner above the conversation, failing tool card open | red status bar, Problems tab in the context panel | top banner |
| Cost | least new UI; fewest regions | most regions; needs width, so the narrow layout collapses panels | least visible structure; relies on the switcher and keyboard |
