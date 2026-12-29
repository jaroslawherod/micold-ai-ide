# Feature Specification: System Packages Without Root

**Created**: 2026-12-28

**Status**: Implemented

**Input**: issue #2597 and the owner's decisions of 2026-12-17: a rootless prefix, no weakening of the pod security context,
installed packages kept in the user's data volume.

## User story

A session misses a system library or tool. It runs `micold-apt install <package>` and the program that needed it starts, in
this session and in later ones, without a new image.

## Requirements

- **FR-001**: On a Linux daemon that has `apt-get` and `dpkg-deb`, every session and setup script has `micold-apt` on its `PATH`.
- **FR-002**: `micold-apt install` downloads the named packages and the dependencies the system does not have, without
  recommended packages, and unpacks them into `~/.local/apt`. It offers `update` and `list` as well.
- **FR-003**: A package the system already has is never unpacked, also when apt asks for a newer version of it.
- **FR-004**: The prefix's program directories are at the end of the session's `PATH`, its library directories on
  `LD_LIBRARY_PATH`, after what the environment already holds. They apply to what a running session unpacks too.
- **FR-005**: What was unpacked stays on the daemon's data volume and is used by later sessions, also after the pod is made again.
- **FR-006**: apt's index is read with the system's sources and keyrings; the Debian mirrors over HTTPS.
- **FR-007**: No pod, image or chart setting changes: no root, `sudo`, setuid helper, capability or
  `allowPrivilegeEscalation`.

This refines FR-018 of `specs/1439-container-dev-toolchain`: a session still cannot change the system (`apt-get install`
fails as before), but it can unpack packages for itself.

## Security impact

- **Privilege**: none added. Everything runs as the daemon's non-root user, on a read-only root file system, with all
  capabilities dropped and `allowPrivilegeEscalation: false`. A setuid bit in a package gives nothing: the file belongs to that
  same user, and the pod forbids new privileges.
- **What can be installed**: any package of the configured apt sources; there is no allowlist. A session could already download
  and run a program, so this adds convenience, not reach. `micold-apt` is not a control: it is a script the session user runs.
- **Where code comes from**: apt checks the archive signatures with the image's keyrings, as at image build. Maintainer scripts
  never run, so installing runs no package code.
- **Persistence**: an unpacked library is on `LD_LIBRARY_PATH` of every later session of that daemon. A session that writes a
  harmful file into the prefix reaches those sessions, as it already could through the home directory's shell files. The daemon
  process's own environment does not change. `rm -rf ~/.local/apt` removes it all.
- **Updates**: unpacked packages get no security updates when the image does. `micold-apt update` followed by
  `micold-apt install` of the same names unpacks the newer versions.
- **Network**: the only traffic is HTTPS to the apt mirrors, which the daemon network policy (#3015) already allows. A source
  of an own image that is not a Debian mirror is used as written.

## Limits

- No maintainer scripts: a package that needs them (alternatives, generated caches, users, services) stays a build-time install
  (#2596).
- Only `PATH` and `LD_LIBRARY_PATH` are set: no headers, `pkg-config` files or data directories of the prefix are searched.
- A package built for a newer version of a system library may not load until the image is rebuilt.
- "Per user volume" means the data volume of the daemon: a daemon whose pod has its own volume unpacks its own packages.
- An operator who allowlists `LD_LIBRARY_PATH` for sessions replaces the value of FR-004, and the prefix's libraries are not found.
