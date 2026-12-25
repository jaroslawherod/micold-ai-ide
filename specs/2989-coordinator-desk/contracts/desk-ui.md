# Contract: addresses and test ids

## Addresses

| Address | Shows |
|---|---|
| `/` | desk; replaced by `/coordinator?id=<resolved>` once the list is known |
| `/coordinator?id=<id>` | desk on that coordinator; an unknown id is replaced by the first |
| `/coordinator?id=<id>&view=needs\|board\|workers\|queue` | that view, phone and compact |
| `/coordinator?id=<id>&worker=<unit>` | desk with that worker's session in the centre, every width; may follow `view=`; dropped when another coordinator is picked, ignored when the unit is not a worker of this one |
| `/coordinator?id=<id>&drawer=1` | desk with the phone drawer open |
| `/sessions` | All sessions (today's Overview and tree) |
| `/sessions?session=`, `?changes=`, `?runs=`, `&file=` | as `/` today |
| `/?session=`, `?changes=`, `?runs=` | redirected to `/sessions` with the same query |
| `/settings` | as today; opens sessions at `/sessions?session=`; back without a history opens the desk on this window's coordinator |

Other query parameters are kept by the redirects.

## Test ids

`desk`, `desk-loading`, `desk-empty`, `coordinator-list`, `coordinator-row-<name>` (with
`coordinator-row-state-<name>`, `coordinator-row-badge-<name>`), `new-coordinator-action`,
`all-sessions-entry`, `desk-header`, `coordinator-state`, `coordinator-projects`, `desk-menu`,
`desk-needs-badge`, `coordinator-tab-chat|kanban|children`, `coordinator-chat`,
`coordinator-composer-disabled`, `coordinator-read-only`, `desk-side`, `coordinator-needs-you`,
`needs-you-position`, `desk-workers`, `desk-workers-summary`, `desk-queue`, `desk-view-back`,
`coordinators-destination` (drawer header of `/sessions`; in its rail `rail-destination-coordinators`),
`desk-item-area`. Ids that exist today keep their names.
