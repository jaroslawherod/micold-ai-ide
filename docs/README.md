# Micold AI IDE

Micold runs AI coding sessions on several branches at once. A coordinator takes your goal, gives the work to
workers, each with its own git worktree and pod, and asks you when it needs a decision. You watch and steer
them in a web client.

## User guide

For people who use the app.

1. [Coordinators](user-guide/coordinators.md): create one, tell it what you want, answer and approve.
2. [The board and stuck tasks](user-guide/board.md).
3. [Project flows](user-guide/project-flows.md), [sessions of your own](user-guide/sessions.md),
   [agent tools](user-guide/agent-tools.md).

## Admin guide

For people who install and run Micold.

- [Install](install.md): [on one computer](admin-guide/local.md) or
  [in a cluster](admin-guide/kubernetes-install.md).
- [Daemons and their images](admin-guide/kubernetes-daemons.md),
  [daemon configuration](admin-guide/daemon-configuration.md).

## Contributor guide

[CONTRIBUTING.md](https://github.com/jaroslawherod/micold-ai-ide/blob/main/CONTRIBUTING.md).
