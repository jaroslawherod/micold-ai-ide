# Feature Specification: Limit what daemon pods can reach on the network

**Feature Branch**: `claude/project-thread-zrqqdd` (spec number = issue number)

**Created**: 2026-12-25

**Status**: Closed 2026-12-25 — shipped in the one PR of issue #3015

**Input**: Issue #3015 "M1: Limit what daemon pods can reach on the network", a task of epic #3014: "An administrator turns on one
setting, and coordinator and worker pods reach only DNS, the orchestrator, public addresses on port 443 and the services the
administrator named. It is on in the local stack and in the values the install guide shows (Q1), and the list of services is empty
(Q2). Out: site names, rules per role or template."

**Binding source**: the *Plan* section of #3014 (M1, its Decisions, its Risks and the defaults taken for Q1 and Q2), reviewed before
this spec. This spec does not reopen it. Q1 and Q2 stay open for the owner; a later answer changes a default, not a requirement's shape.

## Terms

- **Daemon pod**: a pod that Micold creates in the *sessions namespace* to run a daemon: a coordinator's, a worker's, or that of a
  daemon a user added. All carry the same daemon label today.
- **Sessions namespace**: the one namespace the installation creates daemon pods in. It is the installation's own namespace unless the
  administrator names another.
- **The policy**: the set of network rules this feature adds for daemon pods. It is not the existing setting that restricts the
  orchestrator, the web client and the listener (*the existing policies*), which stays as it is.
- **Exception**: an entry the administrator adds to name a destination that daemon pods may reach besides the fixed ones.
- **Blocked ranges**: 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 100.64.0.0/10 and 169.254.0.0/16 (which holds the cloud metadata
  address 169.254.169.254), and the cluster's own pod and service ranges where the administrator has named others.
- **Public address**: an IPv4 address outside the blocked ranges.
- **The check**: the one command that tries connections and tells whether the policy really stops the forbidden ones.
- **Ordinary pod**: a pod without the daemon label, which the policy does not touch. It is the control in the check and in the tests.

## Background: what exists today (read in the tree, main e27b9c8)

- Nothing limits a daemon pod's connections. The existing policies select the orchestrator, web and listener pods only
  (`deploy/helm/micold/templates/networkpolicy.yaml`), and refuse to render together with published node ports, which the local stack uses
  (`micold.nodePortChecks` in the chart's `_helpers.tpl`).
- The existing policies' list of private ranges can be narrowed: the install guide tells the administrator to replace it by the real pod and
  service ranges (`docs/user-guide/kubernetes-install.md`, *Restrict the network*). It has neither 100.64.0.0/10 nor 169.254.0.0/16.
- The orchestrator has separate ports for daemon links (8443 by default), enrolment (8444), the client API and monitoring.
- Where the client API is on, it listens on the orchestrator pod's loopback by default: other pods reach it only where the installation
  binds it to every address or publishes it on a node port. The workers end-to-end suite does neither today.
- The repository says in several places that kind's own network does not enforce policies. It does since kind v0.24; the project uses v0.33.
- The workers end-to-end suite uses a fake GitHub inside the cluster over plain HTTP on port 8080, so it needs an exception.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A tricked agent cannot reach the private network (Priority: P1)

The administrator turns the policy on. A process in a coordinator's or worker's pod that tries the database, another pod, a host in the
private network or the cloud metadata address gets no connection, and nobody can open one to that pod. The agent's normal work goes on:
its session links, talks to the Claude API, and clones and pushes over HTTPS.

**Why this priority**: this is the protection itself; every other story makes it usable. A block that also stopped the work would be turned off.

**Independent Test**: in a cluster with the policy on, try each destination of the table in FR-004 from a real worker's pod and from an
ordinary pod, then run a worker's task to a pushed commit.

**Acceptance Scenarios**:

1. **Given** the policy is on and a worker is running, **When** a process in its pod tries the database, another pod, the orchestrator's client
   API (where the installation exposes it to pods), an address in each blocked range or the cloud metadata address, **Then** no connection opens, while an ordinary pod opens a connection to the same targets.
2. **Given** the policy is on, **When** another pod, a second daemon pod included, tries a port on which a process in a daemon pod listens, **Then** no connection opens.
3. **Given** the policy is on, **When** a new worker starts, **Then** its pod enrols, links, and its session answers a prompt.
4. **Given** the policy is on and no exception is named, **When** a process in a daemon pod clones from and pushes to a Git server on a public
   address over HTTPS on port 443, **Then** both succeed.
5. **Given** the policy is on, **When** a process in a daemon pod tries another port than 443 on that same public address, **Then** no connection opens.
6. **Given** a coordinator, a worker and a daemon that a user added all run, **When** each tries the same destinations, **Then** all get the same results.

---

### User Story 2 - The administrator names a service that agents need (Priority: P2)

A team's agents need a Git server, a package registry or a tool server inside the cluster or the private network. The administrator adds
it to the list, with its port, and agents reach that one and nothing else beside it.

**Why this priority**: without it, the policy is unusable for anyone with a private service. It has no value without story 1.

**Independent Test**: run two services in the cluster, name one of them, and try both from a daemon pod.

**Acceptance Scenarios**:

1. **Given** the policy is on and a service in the cluster is named by its pods' labels and a port, **When** a daemon pod connects to it on that port, **Then** the connection opens.
2. **Given** the same setup, **When** a daemon pod tries another port of that service, or a second service that was not named, **Then** no connection opens.
3. **Given** an address range in the private network is named with a port, **When** a daemon pod connects to an address in it on that port, **Then** the connection opens, and an address outside the range stays blocked.
4. **Given** an entry with no destination, no port, or an address range that is not valid, **When** the administrator installs or upgrades, **Then** it is refused with a message that names the entry and what is wrong, and the running installation is unchanged.
5. **Given** the list is empty, **When** the policy is on, **Then** daemon pods reach the fixed destinations only.

---

### User Story 3 - The administrator checks that the block is real (Priority: P2)

A cluster whose network ignores policies looks the same as one that enforces them. The administrator runs one command and learns
whether forbidden connections really fail.

**Why this priority**: a policy that is present but not enforced is worse than none, because people rely on it.

**Independent Test**: run the check with the policy on, with the policy deleted, on a network that does not enforce it, and with the test target down.

**Acceptance Scenarios**:

1. **Given** the policy is on and enforced, **When** the administrator runs the check, **Then** it succeeds and says that the forbidden connection failed and the same connection from an ordinary pod worked.
2. **Given** the policy is off or was deleted, **When** the check runs, **Then** it fails and says that a daemon pod reached what it must not.
3. **Given** the policy is present but the cluster's network does not enforce it, **When** the check runs, **Then** it fails in the same way.
4. **Given** the check's target is down or unreachable for everybody, or one of its test pods cannot start or finish, **When** the check runs, **Then** it fails and says that the test itself did not work, not that the policy does.
5. **Given** the check ran, with any result, **When** the administrator looks at Micold, **Then** no daemon was added or changed, and a second run gives the result of the state at that time.

---

### User Story 4 - Turning it on, off or upgrading holds no surprise (Priority: P2)

An administrator with running workers upgrades and nothing changes, except that the notes say the policy is off. Later the administrator turns it on, or off again,
and no worker is interrupted by a restart.

**Why this priority**: a silent cut-off of a private Git server in an upgrade would break running installations.

**Independent Test**: upgrade an installation of the previous version with a running worker, then turn the policy on and off, and compare the pods before and after.

**Acceptance Scenarios**:

1. **Given** an installation that never set the policy, **When** it is upgraded, **Then** the policy is off, daemon pods reach what they reached before, and the notes printed at the end say that it is off and how to turn it on.
2. **Given** running coordinators and workers, **When** the policy is turned on, turned off, or its list of exceptions changed, **Then** none of their pods restarts.
3. **Given** the policy was just turned on, **When** a running daemon pod starts a new forbidden connection, **Then** it is refused, as in a pod made later.
4. **Given** the policy is on, **When** the administrator upgrades or reads the notes, **Then** the warning is not shown.
5. **Given** only the user guide, **When** the administrator follows it, **Then** they can turn the policy on, name a service and run the check, and they
   find what the policy allows, what it blocks and what it does not stop (FR-018, FR-019), with no statement left that kind's own network does not enforce policies (FR-020).

---

### User Story 5 - The local stack is protected from the start (Priority: P3)

Somebody starts the local stack on their computer. The policy is on without any action, the start checks it, and the owner can add a
service of the home network or turn the policy off without touching the repository.

**Why this priority**: it makes the protected setup the everyday one, but it only applies stories 1 to 3 to one environment.

**Independent Test**: start the local stack, read the result of the check, name a service, turn the policy off, and look at `git status`.

**Acceptance Scenarios**:

1. **Given** a computer without the stack, **When** the owner starts it, **Then** the policy is on, the check runs and its success is printed, and the API and web client answer on their published ports as before.
2. **Given** a running stack whose policy was deleted from the cluster, **When** the owner repeats the check, **Then** it warns that daemon pods are not restricted.
3. **Given** the check fails during a start, **When** the start ends, **Then** the stack is up and usable and the warning is among the last lines printed.
4. **Given** the owner named a service or turned the policy off in the documented place outside the repository, **When** the stack starts, and starts again later, **Then** that choice applies each time and the working copy has no change.
5. **Given** the owner turned the policy off, **When** the stack starts, **Then** it says that daemon pods are not restricted, and does not report a failed check.

---

### Edge Cases

- **The first moments of a pod**: a policy can take a moment to reach a new pod. A daemon pod's start (enrolment, clone) succeeds although some connections may be refused at first, and the check waits for the policy before it judges. The guide says that a forbidden connection may succeed in that moment on some networks.
- **Connections that are already open** when the policy is turned on may last until they close, depending on the cluster's network. New ones are refused. The guide says so.
- **The pod's own node**: Kubernetes does not promise to block a pod's connection to its own node, nor the node's connection to its pods. The tests find out what happens on both networks used in CI, and the guide states the result.
- **The sessions namespace is the installation's own, or another one**: both work. In the first case the policy does not touch the database, orchestrator, web and listener pods beside the daemon pods.
- **The cluster's ranges were narrowed**: when the administrator set the existing list to the real pod and service ranges, the five fixed ranges stay blocked for daemon pods.
- **The cluster uses public-looking addresses for pods or services**: they count as blocked once the administrator named them as the cluster's ranges. The guide says so.
- **DNS on a node-local address** in 169.254.0.0/16, and **an orchestrator address outside the cluster** that is private or has a port other than 443 (a public name that leads to a private address included): each needs an exception. The guide names both cases. An exception can therefore open UDP as well as TCP.
- **An exception by pods is told by the pods' own port**, which can differ from the port of the service in front of them. The guide says so.
- **A very wide exception** (for example every address on every port) is accepted: it is the administrator's choice.
- **IPv6**: closed, except for a range that an exception names.
- **Several sessions at once**: all daemon pods share one rule set, so one worker cannot reach another worker's pod, and the number of pods changes nothing.
- **Both settings at once, or only one**: the policy works with the existing policies on or off, and with published node ports.
- **An installation that creates no daemon pods**: no warning is shown, and turning the policy on does no harm.
- **Two checks at once, or a check that was interrupted**: a later run is not blocked by what an earlier one left.
- **Browsers**: nothing in the web client changes, so no browser differs.

## Requirements *(mandatory)*

### Functional Requirements

**What the policy allows and blocks**

- **FR-001**: The administrator MUST be able to turn the policy on and off with one setting of its own, independent of the existing policies and combinable with published node ports.
- **FR-002**: With the policy on, it MUST apply to every daemon pod in the sessions namespace, whatever its role or template, with the same rules, and to no other pod.
- **FR-003**: With the policy on, no pod MUST be able to open a connection to a daemon pod.
- **FR-004**: With the policy on, a daemon pod MUST be able to open exactly these connections:

  | Destination | Allowed on | Everything else there |
  |---|---|---|
  | The cluster's DNS | 53, UDP and TCP | blocked |
  | The orchestrator | its daemon-link port and its enrolment port | blocked: client API, monitoring |
  | Public addresses | TCP 443 | blocked: every other port, and UDP 443 |
  | The blocked ranges, with the database, other pods, private hosts and the cloud metadata address | nothing | blocked |
  | What an exception names | the ports it names | as above |
  | IPv6 addresses | nothing | blocked |

- **FR-005**: The five fixed blocked ranges MUST NOT be removable or narrowed by any setting; ranges the administrator names as the cluster's own MUST be blocked in addition. Only an exception opens a part of them.
- **FR-006**: With the policy on, a coordinator's and a worker's session MUST still start, link, reach the Claude API, and clone and push over HTTPS on port 443 to a public address, with no exception, where DNS and the orchestrator are reached at their in-cluster addresses.

**Exceptions**

- **FR-007**: The administrator MUST be able to list exceptions for the installation. An entry names a destination, either an address range or pods by label (in the sessions namespace unless the entry names another), and one or more ports, TCP unless it says UDP. The list MUST be empty by default.
- **FR-008**: An entry without a destination, without a port, or with an invalid range or port MUST be refused at install and upgrade with a message that names the entry and the fault.
- **FR-009**: A destination or a port of a destination that no entry names MUST stay blocked.

**The check**

- **FR-010**: One command, usable at any time after an install, MUST tell whether a forbidden connection from a pod with the daemon label fails while the same connection from an ordinary pod succeeds. It MUST succeed only when both are true.
- **FR-011**: The check MUST fail when the policy is off, missing or not enforced, and when the test did not work: the ordinary pod cannot reach the target, or either test pod does not start or finish. Its message MUST tell these two cases apart: *the pod is not restricted* and *the test did not work*.
- **FR-012**: The check MUST NOT add, change or stop a daemon, restart a pod or need any access to the internet beyond fetching images, and a run MUST NOT be prevented by an earlier one.

**On, off and upgrade**

- **FR-013**: Turning the policy on or off or changing the exceptions MUST restart no daemon pod, and MUST apply to pods that already run.
- **FR-014**: The policy MUST be off in an installation that did not choose, new or upgraded. While it is off and the installation creates daemon pods, the notes printed after an install or upgrade MUST say so and how to turn it on.

**The local stack**

- **FR-015**: The local stack MUST start with the policy on and run the check at each start. A failed check MUST print a warning and MUST NOT stop the start.
- **FR-016**: The owner of a local stack MUST be able to add exceptions and to turn the policy off without editing a file of the repository, and the choice MUST stay in effect at later starts. With the policy off, the start MUST say so instead of running the check.
- **FR-017**: The local stack's test mode with the fake GitHub MUST work with the policy on.

**Documentation**

- **FR-018**: The user guide MUST say how to turn the policy on, what is allowed and blocked (among it Git over SSH, plain HTTP on port 80, DNS servers outside the cluster, and IPv6), how to name a service, how to run the check and read its result, and how to do all of this in the local stack. The values that the guide's section *Restrict the network* tells the administrator to copy MUST have the policy on.
- **FR-019**: The user guide MUST say what the policy does not stop: data sent to any public site on 443, to GitHub or through DNS lookups; names, because it filters addresses; the pod's own node, as far as the tests show; connections already open; the first moments of a pod; and daemon pods outside the sessions namespace.
- **FR-020**: The statements in the repository that kind's own network does not enforce policies MUST be corrected: in `deploy/helm/micold/values.yaml`,
  `deploy/helm/micold/README.md`, `docs/user-guide/kubernetes-install.md`, `deploy/kind/policy.yaml` and `scripts/e2e/e2e-kind-policy.sh`.

### Verification required by the plan of #3014

These come from the issue's *Tests*. The plan and the tasks must cover each.

- **V-001** (kind's own network): the `workers` suite runs with the policy on and the fake GitHub as a named service. A new test tries each forbidden target from a real worker's pod, and from an ordinary pod that must succeed. For the test, the installation exposes the client API to pods. Every forbidden target has a stand-in
  that the ordinary pod reaches: the database and another pod stand for 10.0.0.0/8, and containers outside the node hold one address in each of
  172.16.0.0/12, 192.168.0.0/16 and 100.64.0.0/10 and play the metadata address for 169.254.0.0/16.
- **V-002** (kind's own network and Calico): a pod with the daemon label reaches a stand-in on a 203.0.113.x address, in a container beside the node, on 443 and is refused on another port there, while an ordinary pod reaches both. One clone and one push over TLS on 443 go to that stand-in with no exception named.
- **V-003** (Calico): a new case of the `policy` suite with pods that carry the daemon label, in a sessions namespace of its own. It tries the database and another pod;
  the stand-ins of V-001 for the other blocked ranges, the metadata address and the client API are not repeated there.
- **V-004**: every new check has a row in `scripts/ci/ci-kind-checks.txt`; the Calico ones run on pull requests.
- **V-005**: `scripts/tests/chart-policy.test.sh` and `chart-local.test.sh` cover on and off, the ranges, the exceptions, one and two namespaces.
- **V-006**: one local stack end-to-end row, in the test mode with the fake GitHub (FR-017): the check passes at start, the stack's existing flows
  pass with the policy on, and the check warns after the policy is deleted.

### Key Entities

- **Policy setting**: on or off, one for the installation.
- **Exception**: a destination (an address range, or pods by label with an optional namespace) and its ports, each TCP or UDP. The installation has one list.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Every forbidden destination that an ordinary pod reaches gives 0 connections from a daemon pod: on both networks used in CI the database, another pod and another port
  of a public address; on kind's own network also the client API exposed to pods, an address in each blocked range and the metadata address.
- **SC-002**: With the policy on, the whole existing workers suite passes with exactly one exception, its fake GitHub, and a clone and a push over HTTPS to a public address pass with none.
- **SC-003**: Turning the policy on and off again with running workers restarts 0 pods, and a new forbidden connection from a running pod is refused at most 1 minute after the setting was applied.
- **SC-004**: The check gives its result within 3 minutes and is right in all four cases: enforced, missing, not enforced, target down.
- **SC-005**: An upgrade of an installation that did not choose changes the network access of 0 daemon pods, and its notes name the setting.
- **SC-006**: An administrator can name a service and turn the policy on from the guide alone, with one block of values and one command to check it.

## Assumptions

- The cluster has a network that enforces Kubernetes network policies. Where it does not, the check says so; Micold does not install one.
- The check is run with Helm 3.18 or newer; an older one cannot tell the two failures of FR-011 apart. A check that an exception
  defeats (one that opens the check's own target) reports the pod as not restricted.
- The Claude API and GitHub are reached on public IPv4 addresses on port 443. CI cannot call the real Claude API, so FR-006 is proven there by the stand-in of V-002 and the suites' stand-in for Claude.
- The existing settings that tell where the cluster's DNS is and what its own ranges are also serve the policy; no second place for the same fact is added. Their use here is new, so FR-005 keeps the fixed ranges apart from them.
- "Off in an installation that did not choose" follows the default taken for Q1, and the empty list the one for Q2.
- A choice that stays in effect in the local stack (FR-016) is this spec's reading of "without editing files of the repository": an owner who once turned the policy off should not find it on after the next start. Deleting the stack's data may delete the choice.
- A daemon that somebody runs in another namespace or outside Micold's provisioning is not covered.
- `deploy/environments/prod/micold.yaml` is a test fixture that creates no daemon pods and stays as it is.

## Out of Scope

- A list of allowed site names, and any proxy (M4 of #3014 tries one for GitHub).
- Different rules or exceptions per role, template, project or daemon.
- Changes to the policies of the orchestrator, the web client and the listener, or to the pods' labels.
- A way for a coordinator or a user of the web client to see or change the policy.
- gVisor (#3016), the token gateway (#3018), and limits on data sent to public sites.
