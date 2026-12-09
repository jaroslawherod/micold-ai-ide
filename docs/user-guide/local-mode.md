# Local mode: the orchestrator serves the client and signs you in

Local mode runs the orchestrator for one person on one computer. One process serves the web client
and the API on the same address, listens on loopback only, and signs you in with a one-time link.
It keeps its data in SQLite; there is nothing else to install or configure.

## Starting it

```sh
micold-daemon orchestrator --serve-web
```

- The address is `127.0.0.1:8737` unless you pass `--api-addr`. Local mode refuses an address that is
  not loopback, and a PostgreSQL `database` in the configuration file, and the message names the
  option or key at fault.
- The client files come from the directory `--web-dir` names, else `MICOLD_WEB_DIR`, else
  `<directory of the executable>/../share/micold/web`. The directory must hold `index.html`; if it
  does not, the start fails and names the path it looked in.
- The browser's own origin, `http://127.0.0.1:8737`, is allowed without `--allow-origin`. Another origin
  is refused.
- If the port is taken, the start fails with a non-zero exit and names the address.

## Opening the sign-in link

When the output is a terminal, the orchestrator prints one line with a link:

```
http://127.0.0.1:8737/?link=<token>
```

Open it in your browser. The page signs you in and removes the link from the address bar; a reload
keeps the session. A link works once and expires after ten minutes. Starting the orchestrator again
cancels every link printed before.

When the output is not a terminal (a service, a pipe), nothing is created and the line reads:

```
local mode ready on http://127.0.0.1:8737; run "micold-daemon orchestrator local link" for a sign-in link
```

The link is a credential. It is never written to a log.
