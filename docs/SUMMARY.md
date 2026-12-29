# Summary

[Micold AI IDE](README.md)
[Installing Micold AI IDE](install.md)
[Licences](licences.md)

---

# User guide

- [The web client and the local stack](user-guide/web-client.md)
- [Tools for the AI in your sessions](user-guide/agent-tools.md)
- [The daemon configuration file](user-guide/daemon-configuration.md)
- [Enrolling daemons with certificates](user-guide/enrolling-daemons.md)
- [Orchestrator mode: one registry of your daemons](user-guide/orchestrator-mode.md)
- [Orchestrator storage: local mode or PostgreSQL](user-guide/orchestrator-storage.md)
- [The orchestrator's certificate authority: backup, restore and loss](user-guide/orchestrator-ca.md)
- [Running the session service in a Kubernetes cluster](user-guide/kubernetes-daemons.md)
- [Installing the orchestrator in a Kubernetes cluster](user-guide/kubernetes-install.md)
- [Provisioned daemons: the orchestrator creates the daemon for you](user-guide/provisioned-daemons.md)
- [Daemon templates and the daemon listener](user-guide/daemon-templates.md)
- [Coordinators and their state area](user-guide/coordinators.md)
- [Token use](user-guide/token-use.md)
- [Projects and their repositories](user-guide/projects.md)
- [The flow of a project](user-guide/project-flows.md)
- [A customer edge: read-only Grafana and Kubernetes tools in a remote cluster](user-guide/edge.md)

# The session service

- [The Micold session daemon](daemon.md)

---

# Developing Micold AI IDE

- [The CI pipeline](development/ci-pipeline.md)
- [CI speed: measurements and options](development/ci-speed.md)
- [Diff guardrails: coverage and mutants](development/diff-guardrails.md)
- [The shared target directory and build lock](development/shared-build.md)
- [End-to-end tests on kind](development/kube-e2e.md)
- [The duplication budget](development/duplication.md)
- [Duplication triage](development/duplication-triage.md)
- [Role prompts for coordinator and worker sessions](development/role-prompts.md)
- [Operations as use cases](development/session-operations.md)
- [The daemon state's locks](development/daemon-state-locks.md)
- [Orchestrator roles: Orca analysis](design/orchestrator-roles-orca-analysis.md)
- [Orchestrator roles: decisions log](design/orchestrator-roles-decisions.md)
- [The documentation site](development/docs-site.md)
- [The client theme tokens](development/client-theme.md)
- [UI design rules](development/ui-design-rules.md)
- [The client API types and drift check](development/api-types.md)
- [Authentication of the client API](development/auth.md)
- [The web client](development/client.md)
- [Token use: the files of the CLI](development/token-use.md)
- [Autopilot token usage](development/autopilot-tokens.md)
- [Autopilot evals](development/autopilot-evals.md)
- [Orca agent communication](design/orca-agent-communication.md)
