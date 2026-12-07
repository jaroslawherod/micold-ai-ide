# Contract: the git author form (#2261)

## `validateGitAuthor(name: string, email: string): GitAuthorCheck`

Trims both. Rules, in order (they mirror `GitIdentity::new`, `project_registry.rs:87`):

| Input | Result |
|---|---|
| both empty | `{ ok: true, author: null }` (clear) |
| name empty, email filled | name error `...git.nameRequired` |
| name has a control character (code < 32 or 127-159) | name error `...git.nameInvalid` |
| email empty, name filled | email error `...git.emailRequired` |
| email without `@`, or `@` first or last, or any whitespace or control character | email error `...git.emailInvalid` |
| otherwise | `{ ok: true, author: { name, email } }` |

First failing rule wins; the name is checked before the email. No request is sent on an error.

## Component

`GitAuthorEditor` testID `git-author-<project name>`; fields `TextInput dense autoCapitalize="none"
autoCorrect={false}`, `disabled={busy}`; buttons *Save* and *Clear* (Clear disabled with no stored
author or while busy). Field error shown as `Text accessibilityRole="alert"` under the field.

## Catalog keys (en and pl), prefix `settings.orchestratorProjects.git.`

`title`, `hint`, `current` (`Git author: {name} <{email}>`), `none`, `name` (`Git author name for {project}`),
`email` (`Git author email for {project}`), `save` (`Save git author for {project}`), `clear`
(`Clear git author for {project}`), `nameRequired`, `nameInvalid`, `emailRequired`, `emailInvalid`.

## Request

`orchestrator.updateProject(identity, { gitIdentity })`, nothing else in the patch. Failure: the
shared `failure` alert of `OrchestratorProjects`.
