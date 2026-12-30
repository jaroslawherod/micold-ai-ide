# Micold AI IDE

Micold runs AI coding sessions on several branches at once. Each task gets its own git worktree and its
own session. Sessions run in Kubernetes pods, so they keep working when you close the browser. You watch
and steer them in a web client.

**Start here**

1. [Install Micold](install.md).
2. [Run it on your computer](user-guide/web-client.md) and start your first session.
3. Let a [coordinator](user-guide/coordinators.md) plan and supervise the work for you.

**More**

- [Project flows](user-guide/project-flows.md): the steps a worker takes from issue to pull request.
- [Tools for the AI in your sessions](user-guide/agent-tools.md).
- [Install in your own cluster](user-guide/kubernetes-install.md) and
  [run daemons](user-guide/kubernetes-daemons.md).
- [Daemon configuration](user-guide/daemon-configuration.md) (reference).
- [Back up the certificate authority](user-guide/orchestrator-ca.md).

Contributors: see [CONTRIBUTING.md](https://github.com/jaroslawherod/micold-ai-ide/blob/main/CONTRIBUTING.md).
