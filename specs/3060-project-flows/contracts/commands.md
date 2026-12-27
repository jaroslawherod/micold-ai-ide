# Contract: `micold-flow` for developers and CI

`python3 micold-flow.pyz <command> [--root <dir>]`, Python 3.11 or later, nothing to install. `--root` is a
checkout of the harness repository; the current directory without it. The commands read files as they lie in the
checkout. None opens a network connection.

| Command | Does | Exit |
|---|---|---|
| `check` | Prints every mistake as `<file>:<line>: <reason>` on standard output, then the warnings, then each variable as `not verified: a worker needs the variable <NAME>` | 0 none, 1 mistakes, 2 could not run |
| `show` | Prints each action with its steps in order: name, kind, layer (`framework`, `preset`, `project`), conditions; the reason of each skip; a replacing `worker.md` in force. `--json` for a program | as `check` |
| `copy <default step> [--as <name>]` | Writes the step to `.micold/flow/steps/<name>/` and prints the line of `flow.toml` that puts it in use | 0, 1 when the folder is there (nothing written), 2 no such default step |
| `combine --json` | For the orchestrator: [bundle.md](bundle.md). `--variables <file>` (the names, one a line), `--commit <sha>`, `--project <name>` | as `check` |

`check` and `combine` share one function for the rules and one for the text.

In a project's CI (the repository is public, FR-027):

```yaml
- uses: actions/checkout@v5
- uses: jaroslawherod/micold-flow@v1     # runs `check`
```

The action works once the public repository exists and has its first release. Until then the guide leaves the
example out.
