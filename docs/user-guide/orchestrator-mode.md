# Orchestrator mode: one registry of your daemons

`micold-daemon orchestrator` runs the daemon binary as an *orchestrator*: a small process that keeps a
list of your daemons. It does not run sessions itself.

## Start it

```sh
micold-daemon orchestrator
```

It stays in the foreground and listens on a local socket (`orchestrator.sock`). It starts no terminal,
no AI session and no child process. `micold-daemon` without the argument is the daemon that runs
sessions, and that one runs only in a Kubernetes pod (see [Kubernetes daemons](kubernetes-daemons.md)).

## Daemons link to it

A daemon links under its `[daemon] id`, such as `build-box-1a2b3c4d` (or `local` when it sets
none). A daemon on the orchestrator's host links over the local socket when its `daemon.toml` has
`[orchestrator_link] enabled = true`. Without `socket` in that table it dials
`/tmp/micold-<uid>/orchestrator.sock`; the orchestrator listens there only when it runs without
`XDG_RUNTIME_DIR`, else on `$XDG_RUNTIME_DIR/micold/orchestrator.sock`, which `socket` must then name. A remote or pod daemon links over TLS with `[orchestrator]`
after `micold-daemon enroll` (see *Enroll daemons with certificates* and *Accept daemon links over
TLS*). The web client reaches every linked daemon through the orchestrator (see *Let a
web page use it*).

If the orchestrator stops, your sessions keep running on their daemons. When it is running again
the daemons link again, so sessions that ended meanwhile show as ended and new ones appear.

### When the orchestrator cannot start

Run `micold-daemon orchestrator` in a terminal: it prints why it cannot start, such as a damaged
`orchestrator/registry.json` (see *Restarting it*) or a socket directory it may not use. A message
`an orchestrator is already running` means another one holds the socket.

## What it lists

A daemon that links to the orchestrator is listed with:

| Field | Meaning |
|---|---|
| `id` | the daemon's stable id |
| `kind` | `kubernetes`; an entry of a removed runtime keeps its old kind (`host`, `ssh`, `container`) |
| `name` | its display name (the id when it has none) |
| `protocol_version` | the protocol version it announced |
| `capabilities` | what it says it can do |
| `health` | `online` while the daemon answers; `offline` once it has been silent for 9 seconds |
| `last_seen` | unix seconds of its last answer |
| `tenant` | the tenant it announced, or `default` |

## Online and offline

The orchestrator checks each link every 3 seconds. A daemon that has not answered for 9 seconds shows
`offline`, and `last_seen` stays at its last answer. It stays listed, and shows `online` again as soon
as it answers. One silent daemon does not change the others.

## A dropped link loses nothing for 15 minutes

When a daemon's link drops (a network cut, the orchestrator's host asleep, the daemon's own
connection lost), the clients connected through the orchestrator keep their conversations with that
daemon. Nothing is ended and nobody has to reconnect or subscribe again: the daemon goes on recording
each conversation's output (terminal output, events, answers), and the orchestrator holds what the
clients send meanwhile, a subscribe or unsubscribe included. When the daemon links again, each side
sends the other what it missed, in order and exactly once, and the conversation goes on.

This holds for 15 minutes. A daemon that has not linked again by then has its conversations ended
as before: requests still waiting are reported with an unknown outcome, then the stream ends with
`daemon-offline`. An orchestrator that restarted holds no conversation, so the daemon closes its own
when it links again; clients reconnect and subscribe again.

Each conversation keeps at most 64 MiB or 65,536 messages of output the orchestrator has not
confirmed. A long, busy outage can exceed that: the oldest output is then dropped, and on resume the
client first gets one gap notice saying how many messages and bytes were lost (`StreamGap` on a
routed connection, `stream_gap` on `/api/ws`), then the output that follows.

## Work orders from an orchestrator

The orchestrator keeps the project registry: each project's repository, git author and GitHub token
mapping. A daemon of this version announces that it takes **work orders**. Creating a worktree on
it, from the web client or for an issue, sends the daemon one order that names the project, the
branch and the issue; the daemon does only the git work and starts the session if the order asks
for one.

The orchestrator builds the order from the registry with the token the project would use: its
mapping, or the one token whose owner is the repository's owner. When two or more tokens could
serve a project and none is mapped, the worktree is refused with `github_token_ambiguous`: map a
token to the project under **Settings**, then try again. No token value travels with an order yet;
handing the project's token to the daemon for the task comes in a later release.

### A daemon one version behind

An orchestrator of this version still accepts a daemon one protocol version older. Such a daemon
announces no work orders, so it is driven the old way: the orchestrator sends it the plain worktree
create it always got, makes no token choice for it, and the daemon keeps using its own GitHub token.
An orchestrator one version older than its daemons refuses them as a version mismatch: update the
orchestrator first.

## A daemon that needs an update

A daemon on a different protocol version cannot join. The orchestrator refuses it with a message that
names both versions, for example `daemon box speaks protocol version 81; this orchestrator speaks
82`, and lists it as `needs-update` with its own version and the orchestrator's. Update the daemon
and let it link again: it then shows `online`. A daemon that is already linked and answering is never
replaced by a refused one, and the other daemons keep their status.

## One link per daemon

Each daemon id is linked once. While a daemon is linked and answering, a second daemon that claims the
same id is refused (`a link for daemon <id> is already open`), and the first one keeps working. A
daemon that reconnects after its connection closed, or after it went `offline`, is accepted at once
and replaces its old link.

A daemon that has just connected holds its id for up to 9 seconds while it finishes the handshake;
another claim on that id in that time is refused. If it does not finish, the id is free again. Two
daemons that claim one id at the same moment never both get in: exactly one is accepted.

## Restarting it

The orchestrator remembers its daemons in a database: by default the SQLite file
`orchestrator/orchestrator.db` in your data directory, or a PostgreSQL server you name in the
configuration. See [Orchestrator storage](orchestrator-storage.md). After a restart every daemon it
knew is listed again, `offline` at first (a `needs-update` daemon too), and each shows `online` as soon
as it links again; its entry is updated, not added twice. Your daemons keep running their sessions
while the orchestrator is stopped.

If the database cannot be opened, the orchestrator does not start and says why. If saving fails (a
full disk or a lost database server, for example), the orchestrator says so on its error output and
carries on; the next change tries again.

### Stopping it (`SIGTERM`)

On the first `SIGTERM` (or `SIGINT`), which is what Kubernetes sends when it replaces the pod, the
orchestrator drains instead of dropping everything:

1. `/readyz` answers 503 from then on, and `micold_orchestrator_shutting_down` reads 1. `/healthz`
   and `/metrics` keep answering.
2. It stops accepting new daemon links, web clients and enrollment requests. A client that connects
   at that very moment is sent the notice below and closed, and counted as a `shutting_down`
   refusal.
3. Every connected web client gets `{"type":"going_away"}` and then a close with code 1012. The web
   client reconnects after a random 0 to 1 s and shows no error. Every TLS daemon link is closed
   with 1012 and its daemon redials within a second, not as a failure. A daemon on the local socket
   sees the socket close, as it does when the orchestrator stops any other way.
4. A request already accepted, and a database write already begun, finish and are answered first.
5. The process exits with code 0 once everything is done, and in any case 25 s after the first
   signal: a peer that never disconnects, or a write that never finishes, does not hold it. A
   second signal during the drain is logged and changes nothing; it neither extends nor shortens
   the 25 s.

## Let a web page use it (`--api-addr`)

The orchestrator can also serve an API for the web client: JSON messages over a WebSocket at
`/api/ws`. It is off unless you give it an address:

```sh
micold-daemon orchestrator --api-addr 127.0.0.1:8730 --allow-origin http://127.0.0.1:8731
```

| Setting | Environment variable | What it does |
|---|---|---|
| `--api-addr <address:port>` | `MICOLD_ORCHESTRATOR_API_ADDR` | Where the API listens. Without it, nothing listens. Only a loopback address (`127.0.0.1`, `::1`) is accepted until a sign-in provider can be configured: a non-loopback address without one is refused at start, with an error that names `auth.providers`. |
| `--allow-origin <origin>` (repeat it for each) | `MICOLD_ORCHESTRATOR_ALLOW_ORIGINS` (comma separated) | The web pages allowed to connect, each an exact origin with its port, such as `http://127.0.0.1:8731`. `http://127.0.0.1:8731` does not allow `http://127.0.0.1:9999`. There is no wildcard. |

A flag wins over its variable. A page from any other origin is refused before it can send anything,
and the orchestrator logs `refused origin <origin>` as a warning. A program that is not a browser
(and so sends no origin) may connect from the same machine only.

### Every request needs a token

The API is never open. A socket must send an access token as its first message, within 10 seconds,
or it is closed (code 4401 for a missing or invalid token, 4408 for silence) and is sent nothing.
The token is never accepted in the URL. Each message is then allowed under the signed-in user's role
at that moment: a role change applies to the very next message, and a removed user's sockets close
within two seconds. A socket also closes when its token expires (15 minutes); the page refreshes
and reconnects, and picks up where it left off.

On your own machine, with no sign-in provider, you sign in with a one-time **local access link**. It
works once and expires after 10 minutes. Make one on the machine the orchestrator runs on:

```sh
micold-daemon orchestrator auth local-link --data-dir ~/.local/share/micold
```

The command prints a token. Open the web page with it as `?link=<token>`: the page redeems the link
and removes it from the address, and you are signed in as the orchestrator's owner. On a fresh
install with no owner yet, the first link you redeem creates the local owner. A link cannot be used
twice; make another for the next browser. The page keeps you signed in for 30 days through a cookie
that rotates every time it is used, and a copy of an old cookie that is presented again ends that
sign-in.

The signing key is generated under the data directory (`auth/signing-key.pem`, readable by you
only) the first time the orchestrator starts. These keys of the `[auth]` table in `daemon.toml`
change it: `signing_key_file` (one or more PEM keys; the first signs, all verify, so a new key can
be added without ending sign-ins), `access_ttl`, `refresh_ttl`, `socket_auth_timeout` and
`rate_limit_per_minute`. The sign-in keys are below.

### Sign in with GitHub or Google

An orchestrator that other people reach over the network signs people in with GitHub or Google.
It refuses to start on a non-loopback `--api-addr` until at least one provider is configured. Make
an OAuth app at the provider, put its client secret in a file readable only by the orchestrator, and
add the provider to the `[auth]` table of `daemon.toml`:

```toml
[auth]
callback_url = "https://micold.example.com/auth/callback"   # the provider redirects here
redirect_uris = ["https://micold.example.com/signin/complete"]  # the web page's return URL

[auth.providers.github]
client_id = "Iv1.0123456789abcdef"
client_secret_file = "/etc/micold/github-client-secret"

[auth.providers.google]
client_id = "1234.apps.googleusercontent.com"
client_secret_file = "/etc/micold/google-client-secret"
```

Register `callback_url` as the OAuth app's callback (redirect) URL. The page shows one button per
configured provider. Signing in runs entirely through the orchestrator: it keeps the client secret
and talks to the provider, and the page only ever receives the orchestrator's own tokens. An
unfinished sign-in expires after 10 minutes (`flow_ttl`).

**Only invited people sign in.** Someone with no invite and no account is refused, and nothing about
them is kept except one entry in the audit log; the refusal does not say whether the account
exists. An invite is a one-time link with a role (viewer unless another is given). It may name an
email address: then the provider must report that address, verified, for the invite to work, and
a mismatch spends nothing. An invite works once and expires. Once someone has signed in, they sign
in again without one. Two people trying one invite at the same moment: exactly one gets it.

**The first owner** of a new deployment signs in with the one-time **bootstrap code** in place of an
invite. Either mount it as a file (`bootstrap_code_file = "/etc/micold/bootstrap-code"`, never
logged), or let the orchestrator make one: on its first start with no owner it writes it once to
its log, on a line marked `BOOTSTRAP-CODE-ONCE`, and never again. The code is valid for 24 hours and
works once; after an owner exists none is made or logged. While no owner exists yet, the offline
command `micold-daemon orchestrator auth bootstrap-code --data-dir <dir>` replaces an unused code
with a new one and prints it. If the code was lost, used up or has expired and still no owner
exists, add `--reset`: `micold-daemon orchestrator auth bootstrap-code --reset --data-dir <dir>`
arms a new code whatever became of the old one and prints it (the old one stops working). Once an
owner exists the command refuses, because there is nothing left to bootstrap.

### Manage people (owner only)

The owner invites people, changes their role, removes them and links further sign-in accounts. The
requests go over the same socket as everything else (`invite_create`, `user_set_role`,
`user_remove`, `identity_unlink`); every one is refused for anyone who is not an owner, and each
writes an audit entry (who did what, never a token or an email address).

- **Invite.** `invite_create` takes a role (`owner`, `operator` or `viewer`), optionally the email
  address the provider must report, and optionally how long it stays valid (60 seconds to 30 days,
  a week if left out). The reply carries the invite token **once**; send it to the person as the
  invite link. Nothing keeps the token itself, so a lost one is replaced by making a new invite.
- **Change a role.** `user_set_role` takes effect on that person's very next message, without
  signing out, and their open pages are told within a few seconds (`role_changed`). It is refused
  with `last_owner` if it would leave nobody as owner.

What each role may do:

- **Owner**: everything, including the orchestrator's settings, its users and enrollment.
- **Operator**: drives sessions on every daemon it can see: start, prompt, answer permissions,
  rename and end sessions, terminals, worktrees, adding and forgetting projects, reviews and setup
  runs. Changing the orchestrator's project registry stays with the owner.
- **Viewer**: reads. A viewer lists daemons and sessions, reads and follows transcripts (a session
  a viewer has open counts as read, as it does for anyone), but the orchestrator refuses every request that changes something with
  `error {code: "forbidden"}` ("a viewer may not change sessions") before it runs: prompts,
  permission answers, effort and mode changes, starting, renaming or ending a session, terminals,
  setup runs, startup scripts, worktrees, projects, reviews and daemon actions. Watching a terminal
  or a setup run is refused too for now. In the web client a viewer's session view is read only (no
  composer, actions or terminal), and a role change shows there within five seconds without a
  reload: see [Reading a session as a viewer](web-client.md#as-a-viewer).
- **Who started, stopped or restarted what.** Starting a session, ending one, stopping its agent
  (**Stop the session** after a stop that did not take effect) and restarting an interrupted task
  each add one audit entry (`session.start`, `session.stop`, `session.halt`, `task.restart`)
  naming the signed-in user (the role only when no user is known), the daemon and the session or
  task (a started session by its id), and the outcome: `ok`, `refused` (by role, or because the
  daemon is not one you may drive) or `failed` (with the reason the daemon gave). A refused
  worktree creation is recorded the same way. An entry never holds a session's first prompt or any
  other text typed, and a failure to write one changes nothing about the request.
- **Remove someone.** `user_remove` closes all their open sockets and ends their sign-in within two
  seconds; a refresh then fails and they are signed out everywhere. The only remaining owner cannot
  be removed (`last_owner`). A removed person can be invited again.
- **Link a second account.** A signed-in person links another GitHub or Google account to their own
  user, so either signs them in: `POST /auth/link/start` with their access token as
  `Authorization: Bearer`, same body as `/auth/start`, then the usual provider round trip; the page
  comes back with `linked=1`. An account that already belongs to another user is refused
  (`error=owned_by_another`) and stays with its owner, and an account is never linked just because
  its verified email matches. `identity_unlink` removes one of your own accounts, but never the
  last one (`last_identity`).

### Check the configuration before you start

`micold-daemon orchestrator config check --config /etc/micold/daemon.toml [--api-addr 0.0.0.0:8730]`
validates the `[auth]` table and the bind rule without starting anything. It prints `ok`, or exits
with an error and one line per problem, each naming the key:

```text
auth.providers.github.client_secret_file: /etc/micold/github-client-secret cannot be read: NotFound
auth.redirect_uris: "http://app.example/sign-in" is http; use https unless the host is loopback
auth.providers: the client API address 0.0.0.0:8730 is not loopback, so a sign-in provider must be configured; none is
```

It checks that the provider ids are `github` or `google`, that each client-secret file, the
bootstrap-code file and the signing-key file exist, can be read and are not empty (a key file must
hold an Ed25519 private key), that redirect and callback URLs are absolute `http`/`https` URLs
(`https` unless the host is loopback), and that a non-loopback address has a provider. A secret's
content is never printed. The orchestrator runs the same check when it starts, so a deployment that
would fail `config check` does not come up.

Sign-in attempts are limited to 10 a minute per client address and per account
(`rate_limit_per_minute`); more get "try again later" without affecting anyone else. Behind a reverse
proxy, list it in `trusted_proxies` so the limit counts the client's address, not the proxy's.

Through the API a page can list your daemons and sessions, read a structured session's conversation,
and follow changes to the list. A `create_session` for Claude Code that leaves out `structured` starts
a structured session in Auto; send `structured: false` for a terminal one. For any other provider,
or a plain terminal, `structured: true` is refused with `not_structured`. It cannot see a terminal session's screen. If the connection drops,
the page picks up where it left off, without missing or repeating a change; after an orchestrator
restart it reloads the whole list instead.

## GitHub tokens of the orchestrator

The orchestrator can keep any number of GitHub tokens itself, each under a name you choose (for
example one per organisation). Open **Settings** in the web client: the section *Orchestrator GitHub
tokens* lists each token's name, the repository owner it is for (if you gave one) and whether its
value is saved. It works with no daemon connected.

- **Add**: give a name, paste the token, and optionally the repository owner it is for (a GitHub user
  or organisation, such as `acme-org`). The value field is a password field the browser does not
  fill in; it is emptied once the token is saved. A name may be used once (`A token of this name
  already exists.`), and a value that is empty or has spaces in it is refused.
- **Replace**: paste a new value (and change the owner) for a token; its name stays.
- **Remove**: when projects use the token, the client names them and asks you to confirm; after you
  confirm, those projects have no token.

A value is never shown again: no answer of the orchestrator, log line or error text carries it.

A project uses the token mapped to it; without a mapping, the one token whose owner is the
repository's owner (letter case does not matter). A token with no owner is used only through a
mapping. Two tokens with the same owner and no mapping: neither is used. There is no default token.

Only the orchestrator's owner may add, replace or remove a token; anyone else is refused (`Only the
orchestrator's owner may change this.`) and still sees the names. While the API has no sign-in, whoever
connects to it on the local machine acts as the owner.

**Security.** Each value is kept in its own file under `github-tokens/` in the orchestrator's data
directory, readable only by the user the orchestrator runs as (directory mode `0700`, file mode
`0600`); the database holds names and owners only. Whoever runs as that user, or administers its
machine or the volume holding its data directory, can read the values. Give each token the least
access it needs.

The per-daemon *GitHub token* in each daemon's settings still works for a daemon that takes no work
orders from the orchestrator (an older daemon). A daemon that does is refused it (*This daemon takes
its GitHub tokens from the orchestrator*); its settings show instead the tokens it holds for work in
progress, by name, never by value.

**Moving from a daemon's own token.** When an upgraded daemon links, the orchestrator takes over what
the daemon had: its projects go into the registry below (a project already there gains the daemon as a
placement) and its stored GitHub token becomes the orchestrator's token `daemon-<daemon id>`, mapped to
those projects that had no mapping. A name already taken by another value gets the daemon's id added
(`daemon-d1-d1`); an equal value is kept as it is. *Orchestrator GitHub tokens* then shows a notice,
once, naming the token and its projects; *Got it* dismisses it in this browser. The daemon deletes its
token file only after the orchestrator confirmed the import; a cut link or a restart retries it, and
nothing is imported twice. Its `projects.json` stays for now.

Next, the orchestrator takes each of the daemon's projects' Jira settings (the connection: Jira
site, project key and account email; and the base URL its Jira links use) into the registry,
unchanged. Only projects the registry still places on that daemon take them: a project or placement
you removed is not brought back. A part the registry already holds (from another daemon, or edited
by you) is kept; a part it lacks is filled from the daemon's. The Jira API token is not moved: it
stays on each daemon. The daemon deletes nothing for this step; a cut link or a restart retries it,
and nothing is imported twice.

### Projects and their tokens

Below the tokens, *Projects* lists the orchestrator's project registry: each project by name and
identity (`remote:github.com/<owner>/<repository>`, `override:<value>` or `local:<daemon>:<path>`)
with the token it uses: *Token: <name>* for a mapping, *Token of the repository's owner* when the
owner rule picks one, *Several tokens match its owner; choose one*, or *No token*. No daemon needs
to be connected: the registry, the mappings and the tokens are the orchestrator's.

The list follows the sidebar. A project you add on a daemon (by path, by GitHub URL or by cloning)
is listed with that daemon as its placement as soon as the daemon accepts it; a project you forget
loses that placement. One repository on two daemons is one project with two placements, and
forgetting it on one leaves the other. When the orchestrator starts, and each time a daemon links,
the registry is checked against the projects the daemon lists, so a project added or forgotten while
the orchestrator was down is put right without you doing anything. A stateless daemon that restarted
gets its placed projects back and keeps its placements.

- **Placed nowhere**: a project no daemon has any more is removed from the list, unless something is
  stored for it (a token mapping, a repository URL or default branch, a git author, Jira settings,
  an environment allowlist or upstream credentials). Then it stays, marked *Placed nowhere*, so
  nothing you set is lost silently. **Delete** removes it after a confirmation that names the
  upstream credentials only it uses; they are removed with it, while a credential another project
  also uses stays. A project still placed on a daemon cannot be deleted (forget it on the daemon
  first); a stale placement left by a forget made while the orchestrator was down is cleared by
  forgetting the project again. Deleting needs the Owner role, and is recorded in the audit log as
  `project.deleted` with the credential names, never a value.
- **Map**: press a token's name under the project; *None* clears the mapping, and the owner rule
  applies again. The token's *Used by* line names the project.
- **Add a project**: type its identity under *Project identity* and press *Add project*.
- **Placements**: the daemons that may run the project's work, each with the project's path on it.
  Type a daemon's id and the path, press *Add placement*; *Remove* drops one.
- **Configuration**: under each project, its *Repository URL* and *Default branch*, and under
  *Jira* its *Jira site* (`https://<name>.atlassian.net`), *Jira project key*, *Jira account email*
  and *Jira link base URL*, as the registry holds them. Change any of them and press *Save
  configuration*; the git author has its own form (below). The Jira settings are saved only when
  you changed one of their fields; until then each daemon keeps its own. Leaving the three Jira
  connection fields empty removes the connection on every daemon of the project; an empty base URL
  removes it too. A value the daemon would not store (a site or base URL that is not `https://`, a
  project key or email it refuses) is refused and nothing is saved. The daemons get the change with
  the project's next task (a new worktree or session): the daemon then uses that Jira connection for
  the project's tickets, with its own stored Jira API token. Saving needs the Owner role; anyone
  signed in can see the values.

- **Git author**: under each project, the name and email its sessions commit as (author and
  committer). The line above the form shows the current one, or *No git author set*. Type a name
  under *Git author name* and an email under *Git author email* and press *Save git author*; to
  change it, edit a field and save again. *Clear git author* (or saving both fields empty) removes
  it, and a session started after that cannot commit unless the machine has a git identity of its
  own. A field that is empty, or an email that is not like `name@example.org`, is refused with a
  message under that field and nothing is saved.

- **Default prompt**: under each project, the text a new session there starts from. It **replaces**
  the daemon's default first prompt for that project (it is not appended to it); a project without
  one uses the daemon's, as before. It takes the same placeholders (`{issue}`, `{issue_title}`,
  `{issue_body}`, `{branch}`, `{type}`, `{name}`; `{{` and `}}` for literal braces) and is at most
  8000 characters, shown as a count beside the box. A text with an unknown placeholder or a lone
  brace, or over the limit, is refused with the reason and nothing is saved. *Clear default prompt*
  removes it. It is stored in the registry, so it survives a restart of the orchestrator, and saving
  it needs the Owner role.

- **MCP servers**: under each project, the MCP servers its sessions may use. Each one is an
  [upstream credential](#credentials-for-mcp-tools-upstream-credentials) mapped to the project, so a
  session reaches it through the credential relay and never holds its token. Enter a name, the
  server's address (`https`, or `http` for localhost; any other address is refused) and its token,
  then press *Add MCP server*: the token is sent as `Authorization: Bearer <token>`. The token is
  **write-only**: its field is emptied once saved and the list shows only *token saved*, never the
  value, in the page, an answer, a log or the audit trail (which names the server). *Replace* asks
  for a new token (a server shared with other projects says so: the new token applies to them too); *Remove* takes the server off the project and, when no other project uses it,
  deletes its credential and the stored value. A new token reaches running sessions at once and a
  removed server's next call fails; a server added or picked applies from the next session start. A
  server the orchestrator already has (added here or in *Settings, Tokens*) can be picked under
  *Or use a server already stored for the orchestrator* instead of entering its token again. A
  name is unique across the whole orchestrator, not only the project: a taken one is refused with
  *This name is taken by another MCP server of the orchestrator*, and nothing is stored. Deleting a
  project placed nowhere deletes the servers only it uses with it, after a confirmation naming
  them. Changing a project's MCP servers needs the Owner role.

- **Environment variables**: under each project, the names of the daemon's variables that its
  sessions and setup scripts also get, besides `PATH`, `HOME`, `LANG` and the other basics. Type a
  name under *Variable name* and press *Add variable*; *Remove* drops one. A name is trimmed and may
  hold letters, digits and underscores, not starting with a digit. A reserved name (`GH_TOKEN`,
  `GITHUB_TOKEN`, `GIT_SSH_COMMAND`, `GIT_ASKPASS`, `GIT_TERMINAL_PROMPT`, `GIT_CONFIG_*`,
  `MICOLD_*` and the other names the daemon owns) is refused with *This variable is set by the daemon
  or carries a credential; use the token store or an upstream credential instead*, and nothing is
  saved. The order carries the names only; the value is the daemon's own. A daemon's own default
  list (`session.env_allowlist` in its configuration file) is shown, read only, under that daemon in *Settings*,
  *Variables for every project of this daemon*; the two are added together.

After an upgrade, a daemon that dropped variables it used to pass on lists their names once under
its row in *Daemons* (names only, never values), with a *Dismiss the notice* button; the orchestrator
keeps it until you press it, across a restart. The session view shows the names a session received.

The registry, its mappings, allowlists, placements and project configuration are kept in the
orchestrator's database and survive a restart. A mapping made before this version is in the
registry after the upgrade.

### GitHub reads need no `gh`

The web client's GitHub reads are done by the orchestrator itself, with the project's token: the
issue list, each worktree's pull request, checks and issue state, a pull request's changed files, its
head and a file's diff. Neither the orchestrator nor the daemon runs `gh` for them, so a daemon (or an
orchestrator image) without the GitHub CLI shows them all, and a daemon of any version is not asked.
The daemon's own settings still decide whether pull request status and GitHub issues are shown.
The repository read is the one the daemon names for the project, chosen as in local mode: `origin`
when it is on GitHub, else another GitHub remote, with SSH host aliases of github.com resolved
(`git@gh-work:owner/repo` reads `owner/repo`). A project's `micold.projectId` does not change it.

When a read cannot be made, the client says why:

- *No GitHub token is mapped to this project or declared for its repository's owner.* Add a token for
  that owner, or map one to the project.
- *Several GitHub tokens are declared for this repository's owner.* Map one of them to the project.
- *GitHub refused the project's token.* The token was revoked or has expired: replace its value.
- A token without access to the repository reads as no access, and GitHub's rate limit as such; the
  orchestrator's log names the token (never its value).

The reads go to `https://api.github.com`; the environment variable `MICOLD_GITHUB_API_URL` points
them elsewhere (for tests and the local kind stack only). In local mode, with no orchestrator, the
daemon still reads GitHub with its own `gh` login, as before.

## Credentials for MCP tools (upstream credentials)

An agent session that needs an MCP or HTTP server with a secret (an API key, a bearer token) never
holds the secret. The orchestrator keeps it; the daemon adds it on each call.

1. In *Settings, Tokens*, under *Upstream credentials for MCP tools*, add a credential: a name (also a
   segment of its local address), the server's URL (`https`, or `http` for localhost), the header the
   value goes in (`Authorization` with the scheme `Bearer`, or for example `X-Api-Key` with no scheme)
   and the value. The value is written to a file only the orchestrator's user can read and is never
   shown again; replacing it asks for a new value, and the daemons holding it for work in hand are
   told at once.
2. Map the credential to the projects that may use it (*Upstreams of each project*). A project with
   none gets none, and a daemon is handed only the credentials of the project it works on.
3. Every session of such a project finds one extra MCP server per credential in its tool list
   (`micold-<name>`): a local address and a token, nothing else. This holds for every session: one
   started by a work order, from the app, by an agent or by a review send. For a session the daemon
   starts on its own, the orchestrator hands the daemon the mapped upstreams ahead of time (in
   memory only), so a daemon holds them for its projects even while no session runs. An older daemon
   gives such a session its upstreams only after *Restart and refresh configuration*. The
   token belongs to the location's task (one per location), not to a work order, so sessions of the
   same location share its lifetime. The daemon forwards each call to the real server with the real
   header, streams the answer back and refuses any call that carries another token. The token stops
   working when the work ends; removing or unmapping a credential makes its next call fail naming it
   (`X-Micold-Credential`). A change of the mapping re-orders the project's running locations: a new
   upstream is held for the next start or restart with refresh, an unmapped one is refused on its
   next call.

### Restart and refresh configuration

A session picks up its upstreams when it starts, so a session already running keeps what it started
with. To pick up a new mapping, choose *Restart and refresh configuration* in the session menu. The
same conversation resumes with its history, bound afresh to the project's current upstreams. Upstreams
no longer mapped are removed from the session and their tokens are refused afterwards. A session that
was unbound at its previous start is bound again when nothing now prevents it. A restart after a crash
is not a refresh: a session that started without the tool server stays without it.

The restart fails with `not_permitted` when you may not change sessions on that daemon (an unknown
daemon answers the same), with `not_found` when the session is unknown, and with
`upstream_unsupported` when the daemon is too old to relay and the project has credentials mapped.
When the orchestrator refuses the hold on the location's task, the restart fails with that reason and
the session stays running.

### Why a session has no MCP tools

When a session's last start left out some or all of its MCP servers, the session view shows a line
under the top bar saying why. It names upstreams, files and errors, never a token or a credential
value. No line means the session is fully bound.

| Notice | What it means | What you can do |
|---|---|---|
| MCP tools turned off | The daemon is an older one, and its settings file has the tools off. | Update the daemon, then restart and refresh. |
| Not supported | The daemon or the agent cannot take the MCP configuration; the line gives the reason. | Update the daemon or agent as the reason says, then restart and refresh. |
| Name taken | Your own configuration in the named file (for example `~/.claude.json` or `.mcp.json`) already defines an MCP server named `micold`. | Rename or remove that `micold` entry, not the file, then restart and refresh. |
| Tool server not running | The daemon's own tool server was not up when the session started. | Check the daemon, then restart and refresh. |
| Binding file not written | The binding file could not be written; the line gives the error. | Fix the cause (for example disk space or permissions), then restart and refresh. |
| Not bound when it started | The session started before binding was possible. | Choose *Restart and refresh configuration* to bind it. |
| Relay unavailable | The daemon's relay could not bind, so the listed upstreams were not added. | Fix the relay on the daemon, then choose *Restart and refresh configuration*. |

A daemon that is too old to relay (no `mcp-relay/1`) is refused for a project with credentials mapped:
*Per-project upstream credentials need a newer daemon.* A daemon whose relay could not bind logs why
and starts the session without those servers. Every change and hand-over is in the audit trail
(`upstream.added`, `upstream.replaced`, `upstream.removed`, `upstream.mapped`, `upstream.handed`) with
the credential's name and the project, never a value. Changing credentials needs the Owner role.

## Limit how fast a page can send requests (`[limits]`)

Each signed-in `/api/ws` connection (one browser tab) has its own request budget, so one noisy tab
cannot slow the others. Set it in the `[limits]` table of `daemon.toml`:

```toml
[limits]
session_requests_per_second = 20
session_request_burst = 100
```

| Key | Default | What it does |
|---|---|---|
| `session_requests_per_second` | `20` | Requests a second one connection may send: a positive integer, or `"off"` for no limit. |
| `session_request_burst` | `100` | How many requests a connection may send at once before the rate applies. Ignored with `"off"`. A positive integer. |
| `upgrades_per_minute` | `60` | Connection upgrades of `/api/ws` a minute one source address may make: a positive integer, or `"off"`. Behind a trusted proxy (`[auth] trusted_proxies`) the forwarded address is the source. |
| `link_bytes_per_second` | `33554432` (32 MiB) | Bytes a second one daemon link carries, in each direction on its own: a positive integer, or `"off"`. |

`0`, a negative number or any string other than `"off"` stops the orchestrator at start with an
error that names the key. The defaults apply when `[limits]` is absent.

A request over the budget is refused with `rate_limited` (reason `session_rate`, message
`session request limit: 20/s, burst 100`). The web client shows "too many requests" in its error
banner. The connection stays open, and requests are served again as the budget refills. Terminal
input and resize (`terminal_input`, `terminal_resize`) take no token: the daemon link's bandwidth
cap bounds them instead. Each refusal adds to `micold_orchestrator_refusals_total{reason="session_rate"}`
(see *Health and metrics*).

An upgrade over `upgrades_per_minute` completes and is then closed with code 4429 and reason
`rate_limited`, before the orchestrator reads any sign-in frame; the web client shows the same
"too many requests" copy and reconnects after its normal backoff. Other addresses are served. Each
one adds to `micold_orchestrator_refusals_total{reason="upgrade_rate"}`.

`link_bytes_per_second` holds each daemon link within 10% of the value, in each direction
separately: what a daemon sends to the orchestrator, and what the orchestrator sends to it, each
against the same value. Traffic over it is slowed, never refused: a client's requests and terminal
input toward a capped daemon wait their turn, its sessions stay open, and the other daemons' links
are unaffected.

The limits apply per orchestrator replica: with three replicas, the whole deployment accepts up to
three times the value. With the Helm chart, set `orchestrator.limits.sessionRequestsPerSecond`
(a number or `"off"`), `orchestrator.limits.sessionRequestBurst`, `orchestrator.limits.upgradesPerMinute`
and `orchestrator.limits.linkBytesPerSecond`; the chart renders them into `[limits]`.

## Health and metrics (`--ops-addr`)

Start the orchestrator with `--ops-addr <host:port>` (the Helm chart sets `0.0.0.0:9090`) to open
its ops listener, a plain-HTTP port for probes and Prometheus. Keep it inside the cluster: no
gateway or ingress should route to it.

- `GET /healthz` answers 200 while the process runs.
- `GET /readyz` answers 200 once the registry is loaded and the link listener is bound.
- `GET /metrics` answers Prometheus text (`text/plain; version=0.0.4`). It is served while the
  orchestrator drains on shutdown too, so the last scrape sees the drain.

| Metric | Type | What it counts |
|---|---|---|
| `micold_orchestrator_linked_daemons` | gauge | daemon links open now |
| `micold_orchestrator_connected_clients` | gauge | signed-in client API sockets open now |
| `micold_orchestrator_bytes_total{channel, direction}` | counter | WebSocket payload bytes; `channel` is `link` or `client`, `direction` is `in` or `out` |
| `micold_orchestrator_refusals_total{reason}` | counter | requests refused; `reason` is `session_rate`, `upgrade_rate`, `sign_in_rate` or `shutting_down` |
| `micold_orchestrator_shutting_down` | gauge | 1 from `SIGTERM` until exit, else 0 |

No label names a user, a session or a daemon. Without `--ops-addr` no port serves `/metrics`; the
client API, link and enrollment ports never do.

## What it will not do

The orchestrator starts no session itself: a request to start one is passed to the daemon it names
and runs there. Sessions stay on your daemons, and keep running if the orchestrator stops.

It never dials a daemon: each daemon dials it, so a firewall or network setting that blocks outbound
connections from the orchestrator's host changes nothing.

Technical detail: [the daemon page](../daemon.md#orchestrator-mode-1724).

## Enroll daemons with certificates (`--enroll-listen`)

The orchestrator has its own certificate authority (CA). With `--enroll-listen` it serves an HTTPS
endpoint where a daemon trades a one-time token and a certificate signing request for a short-lived
certificate. The CA key and certificate are created on the first start under `<data dir>/ca/` (the
directory is `0700` and `ca.key` `0600`) and loaded on every later start, so the fingerprint daemons
pin stays the same. Back that directory up separately from the database: it is deliberately not in
it. See [Enrolling a daemon with a token](enrolling-daemons.md#enrolling-a-daemon-with-a-token) for the
daemon side.

```sh
micold-daemon orchestrator --enroll-listen 0.0.0.0:8443 --public-url https://orch.example:8443
```

| Flag | Variable | Meaning |
|---|---|---|
| `--enroll-listen <address:port>` | `MICOLD_ORCHESTRATOR_ENROLL_LISTEN` | Where the enrollment endpoint listens. Without it, nothing listens and no CA is created. It is TLS, so any address is accepted. |
| `--public-url <https-url>` | `MICOLD_ORCHESTRATOR_PUBLIC_URL` | The orchestrator's public `https://` address. Its host is the name the endpoint's certificate carries, so a daemon that connects to that name verifies it. Required when `--enroll-listen` is `0.0.0.0` or `[::]`; otherwise the listen address is the name. |
| `--cert-lifetime <duration>` | `MICOLD_ORCHESTRATOR_CERT_LIFETIME` | How long an issued certificate is valid: `1h` to `7d`, as `90m`, `24h` or `3d`. The default is `24h`. |

The endpoint refuses a request body over 16 KiB and answers `429` to an address that has failed ten
times in a minute. A token, once used, expired or revoked, is refused and issues nothing.

## Accept daemon links over TLS (`[link_listener]`)

A daemon on another network dials the orchestrator itself over a TLS WebSocket
with its own certificate (mutual TLS). Off by default; turn it on in the configuration file
`--config` names:

```toml
[link_listener]
listen = "0.0.0.0:9443"
cert_file = "/etc/micold/link-server.crt"   # the orchestrator's certificate chain (PEM)
key_file = "/etc/micold/link-server.key"    # its private key (PEM)
client_ca_file = "/etc/micold/daemon-ca.pem" # daemon certificates must chain to this
```

`--link-listen <address:port>` overrides `listen` (or gives it when the table has none; with
neither, nothing listens); the three files come only from the file and are required (rule L3). A peer with no certificate, one from another CA or an expired one
fails the TLS handshake before any link message is read. The daemon's identity is taken from its
certificate (a `urn:micold:daemon:<id>` name, see [the daemon docs](../daemon.md#the-tls-websocket-carrier-1730)):
a daemon that announces another id is refused, naming both, and no registry entry appears. The
files are read again when they change on disk, so a renewed certificate is served at the next
connection without a restart. Daemons dial `https://<host>:<port>` from their `[orchestrator] url`, which must name this
listener's port: `micold-daemon enroll` prints the enrollment endpoint's address as `url`, so when the
link listener uses another port, change the port in the pasted table.
