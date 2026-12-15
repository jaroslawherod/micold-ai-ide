# UI directions (#2381, M1)

Open `index.html` for the three directions side by side, or `direction-a.html`, `-b.html`, `-c.html` one by one. Each page
shows the same eight screens in light and dark: shell with sidebar and session list, transcript with tool cards, composer
(menu open), changes and diff, settings, a dialog, an empty state, an error state. `render.mjs` writes (not committed, git-ignored) `png/<direction>/` with the same boards
as images once rendered (`node mockups/build.mjs && node mockups/render.mjs`). Content is sample data.

No reference screenshots of any other product were available, and none were used. Direction A follows the user's request
(calm, clean, clear hierarchy, focus on the conversation and the work) by qualities only; nothing is copied.

| | A: Quiet focus | B: Calm compact | C: Flat and dense |
|---|---|---|---|
| Character | conversation first, soft, relaxed | quiet editor-like, neutral | hairlines, ink accent, mono details |
| Palette (light) | warm off-white `#faf9f6`, surface `#fff`, text `#2b2925`, accent muted green `#4a6b60` | cool grey `#f4f5f7`, surface `#fff`, text `#1d2129`, accent blue `#2f6fed` | white, border `#dadada`, text `#111`, accent ink `#111` |
| Palette (dark) | `#1d1c1a`, accent `#8fb8a8` | `#14161a`, accent `#6c9cff` | `#0e0e0e`, accent `#ededed` |
| Radii (small / medium / large) | 6 / 10 / 16 | 4 / 6 / 8 | 2 / 3 / 4 |
| Spacing unit | 5 px (relaxed) | 4 px (compact) | 3.5 px (dense) |
| Row height / body type | 34 px / 14 px | 28 px / 13 px | 24 px / 12.5 px |
| Elevation | soft shadow on composer, menus, dialogs | light shadow | none; borders only |
| Font | bundled humanist sans for UI, system mono | system font | bundled sans plus bundled mono |

Implied answers to the open questions (the user decides; these are what each direction means):

| Question | A | B | C |
|---|---|---|---|
| 2 Palette | leave purple Material for warm neutrals plus one muted green | leave purple for cool neutrals plus one blue | leave purple for monochrome; status colors only |
| 3 Density | relaxed, but the transcript stays the widest column | compact | densest |
| 4 Shapes | rounded, no pills (pill only for status chips) | small radii | flat, 2 to 4 px |
| 5 Fonts | one bundled UI font, system mono | system font | bundled UI font and bundled mono |

Question 1 (which screens look worst) is answered from the audit and the user's findings (`../audit.md`, *User findings*); every direction answers them: sidebar tree with D/P/W levels, one chip row in the composer, full-width Settings grid.
