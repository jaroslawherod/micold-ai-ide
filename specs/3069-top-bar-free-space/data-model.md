# Data model

No stored or wire data changes. Client view state only.

| Entity | Fields | Rules |
|---|---|---|
| Bar part | see [contracts/bar-slot.md](contracts/bar-slot.md) | one per source; removed on unmount |
| Plan entry | `daemons: {id,name}[]`, `windows`, `warning` | same windows, percents, resets and warning = one entry; daemons without a reading are in none |
| Session filter | `all`, `needs-you`, `errors`, `working`, `idle` | memory, per window; default `all` |
| Side column choice (M2) | `sideHidden`, `wideSideShown` (both persisted, default false) | board and Workers start hidden, one choice for both |
