# Design reference: proposed, not approved

A text description of the mock for #3069 (four boards at 1600x900, dark theme, theme A colours). The user has not approved it. Where it differs from [spec.md](../spec.md), the specification wins. Sample names and figures are placeholders.

## Shared frame

- **Top bar**, about 48 px, one hairline below. Start: menu button, Micold mark and name. From the content pane's left edge: the screen's identity and controls. End: screen figures and icon buttons, then the global icon buttons (the mock draws two: Settings and account).
- **Sidebar**, about 280 px, flat, one hairline at its end. At its foot the status: one line with a green dot, "Connected", "8 of 27", at the end "Plan 9%" and a chevron.
- **Content** starts about 16 px under the bar.

## Coordinator: chat (status opened)

- Bar: coordinator name in the title style; green dot and "running"; a segmented control Chat / Board / "Workers 5" with Chat filled. End: "$1.97 · 131 tool calls" in caption, details (i), side column toggle (Part 2), overflow.
- Sidebar: "New coordinator", coordinator rows (name, state, worker count, needs-you badge), a divider, "All sessions" with its count and a waiting badge.
- Status panel: a raised card above the line. Heading "Connected", at its end "8 of 27 daemons online"; "Plan, the same on all 8 daemons"; "Weekly", a thin progress bar, "9%"; "Resets Sun 06:00 AM".
- Conversation: the user's message as a bubble at the end side; prose in a readable line; the table and the folded tool cards as wide as the pane (Part 2). Composer at the foot, full width.
- Side column (340 px): "Needs you" with badge and question cards with answer buttons; "Workers" rows with state.

## Coordinator: board (Part 2 beyond the bar)

- Bar as above with Board filled; at the end a "Needs you 2" button replaces the figures.
- No side column. Six columns of equal width across the pane: To do, Plan, Implement, CI, Review and ship, Done. A column head: name and count or n/limit. A card: title, one caption line (age or state), an overflow menu at its top end.

## A session

- Bar: back arrow; "project > worktree > title" with the title in the title style; green dot and "running". End: "$0.84 · 57 tool calls", details, overflow.
- Sidebar: "New session", "Coordinators" with badge, "Overview", "Find a session"; "Needs you · 32" with three rows and "Show 29 more" (Part 2); the project tree; the status line at the foot.
- Content as the chat above, without a side column.

## All sessions

- Bar: "All sessions" in the title style, then chips "All 44" (selected), "Needs you 32", "Errors 2", "Working 6", "Idle 4".
- Content: four columns of cards, each as tall as its content and stacked without row gaps (Part 2). A card: worktree name, project at the end, one line per session with state mark, state word and title.
- No bar at the foot (Part 2).

## Not drawn

The phone, Polish, the light theme, the Workers table, the details panel and the menus. The specification defines the phone bar (FR-012) and what gives way when room runs out (FR-011).
