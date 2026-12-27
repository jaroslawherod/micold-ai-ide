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

A warning is printed as `warning: <text>`. What is for the person at the terminal alone (no mistake found, a wrong call)
goes to standard error.

`check` and `combine` share one function for the rules and one for the text.

## Where another project gets it

From a release of Micold (this repository is public, FR-027). `<version>` is the version of the project's install, so
that the check has the rules and the text of a start there.

| For | Take |
|---|---|
| a developer | `https://github.com/jaroslawherod/micold-ai-ide/releases/download/micold-ai-ide-v<version>/micold-flow.pyz`, or `releases/latest/download/micold-flow.pyz` |
| CI on GitHub | the action, below |
| any other CI | the file, then `python3 micold-flow.pyz check` |

```yaml
- uses: actions/checkout@v5
- uses: jaroslawherod/micold-ai-ide/flow@micold-ai-ide-v<version>
```

The action (`flow/action.yml`) is a composite action with one input, `root` (the current directory without it). It
runs `check` with the runner's `python3` from its own folder and ends with its exit code; it loads nothing else and
needs no token or permission. With a `python3` older than 3.11 it says so and ends with 2.

Both exist from the first release after PR 1 is merged. A later release never changes the file or the tag of an earlier one.
