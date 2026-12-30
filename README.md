# Micold AI IDE

[![CI](https://github.com/jaroslawherod/micold-ai-ide/actions/workflows/ci.yml/badge.svg)](https://github.com/jaroslawherod/micold-ai-ide/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/jaroslawherod/micold-ai-ide)](https://github.com/jaroslawherod/micold-ai-ide/releases/latest)
[![License](https://img.shields.io/github/license/jaroslawherod/micold-ai-ide)](LICENSE)

**Run several AI coding agents side by side, each in its own git worktree, from a web client.**

Each task gets its own branch, worktree and terminal. Sessions run in Kubernetes pods and keep going when
you close the browser. Use [Claude Code](https://www.anthropic.com/claude-code),
[GitHub Copilot CLI](https://github.com/features/copilot/cli), [Pi](https://pi.dev/),
[Codex](https://github.com/openai/codex) or [OpenCode](https://opencode.ai/). A coordinator can plan and
supervise the work for you.

Micold runs on Linux only.

## Quick start

```sh
git clone https://github.com/jaroslawherod/micold-ai-ide.git && cd micold-ai-ide
mise trust
mise run local-stack   # the whole application in a local kind cluster
```

Then open `http://127.0.0.1:8731`.

## Documentation

<https://jaroslawherod.github.io/micold-ai-ide/> (sources in [`docs/`](docs/README.md)):

- [User guide](docs/user-guide/coordinators.md): using the app.
- [Admin guide](docs/install.md): installing, deploying and operating it.
- [Contributor guide](CONTRIBUTING.md): working on the code.

Changes: [`CHANGELOG.md`](CHANGELOG.md).

## License

Apache-2.0.
