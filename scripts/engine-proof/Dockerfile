# The experiment image of #3479: the agent's container with an engine inside. Not a shipped image.
# The base is Debian trixie for podman 5: bookworm, the daemon image's base, has podman 4.3.
FROM docker.io/library/debian:trixie-slim AS common
RUN apt-get update && apt-get install -y --no-install-recommends \
      ca-certificates curl iproute2 iptables nftables python3 python3-venv \
  && python3 -m venv /opt/tc && /opt/tc/bin/pip install --no-cache-dir testcontainers==4.16.0 \
  && groupadd -g 65532 agent && useradd -u 65532 -g 65532 -m -s /bin/bash agent \
  && mkdir -p /lib/modules

# The layout under proof: rootless podman, no daemon. 65532 gets the other IDs of the pod's 65536.
FROM common AS podman
RUN apt-get install -y --no-install-recommends \
      podman uidmap passt slirp4netns netavark aardvark-dns crun fuse-overlayfs catatonit libcap2-bin \
  && mkdir /opt/suid && cp -p /usr/bin/newuidmap /usr/bin/newgidmap /opt/suid/ && chmod u+s /opt/suid/* \
  && chmod u-s /usr/bin/newuidmap /usr/bin/newgidmap \
  && setcap cap_setuid=ep /usr/bin/newuidmap && setcap cap_setgid=ep /usr/bin/newgidmap \
  && printf 'agent:1:65531\nagent:65533:3\n' | tee /etc/subuid >/etc/subgid \
  && echo 'unqualified-search-registries = ["docker.io"]' >/etc/containers/registries.conf \
  && curl -fsSLo /usr/local/bin/kind https://github.com/kubernetes-sigs/kind/releases/download/v0.33.0/kind-linux-amd64 \
  && curl -fsSLo /usr/local/bin/kubectl https://dl.k8s.io/release/v1.37.2/bin/linux/amd64/kubectl \
  && chmod +x /usr/local/bin/kind /usr/local/bin/kubectl

# The comparison under gVisor only: Docker Engine, which needs a daemon as root.
FROM common AS docker
RUN install -d /etc/apt/keyrings \
  && curl -fsSL https://download.docker.com/linux/debian/gpg -o /etc/apt/keyrings/docker.asc \
  && echo 'deb [signed-by=/etc/apt/keyrings/docker.asc] https://download.docker.com/linux/debian trixie stable' >/etc/apt/sources.list.d/docker.list \
  && apt-get update && apt-get install -y --no-install-recommends docker-ce docker-ce-cli containerd.io docker-buildx-plugin \
  && update-alternatives --set iptables /usr/sbin/iptables-legacy && update-alternatives --set ip6tables /usr/sbin/ip6tables-legacy
