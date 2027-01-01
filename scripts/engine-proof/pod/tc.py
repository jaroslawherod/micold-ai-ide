"""Testcontainers, unmodified unless TC_HOST_NETWORK=1, against the engine's API socket (#3479)."""

import os
import signal
import socket
import sys
import time

from testcontainers.core.container import DockerContainer
from testcontainers.core.image import DockerImage
from testcontainers.core.network import Network

HOST_NETWORK = os.environ.get("TC_HOST_NETWORK") == "1"


def container(image, port):
    c = DockerContainer(image)
    # Host networking has no mapped ports: the test itself has to know that.
    return c.with_kwargs(network_mode="host") if HOST_NETWORK else c.with_exposed_ports(port)


def address(c, port):
    if HOST_NETWORK:
        return "127.0.0.1", port
    return c.get_container_host_ip(), int(c.get_exposed_port(port))


def ask(where, data, want):
    last = None
    for _ in range(90):
        try:
            with socket.create_connection(where, timeout=2) as s:
                s.sendall(data)
                got = s.recv(16)
                if got.startswith(want):
                    return
                last = got
        except OSError as e:
            last = e
        time.sleep(1)
    raise AssertionError(f"{where} did not answer {want!r}: {last!r}")


def redis():
    with container("docker.io/library/redis:7-alpine", 6379) as c:
        ask(address(c, 6379), b"PING\r\n", b"+PONG")
    print("tc ok: redis on a reachable port")


def postgres():
    # Its server runs as a second user of the image, so it needs more than one mapped ID.
    with container("docker.io/library/postgres:17-alpine", 5432).with_env("POSTGRES_PASSWORD", "proof") as c:
        for _ in range(90):
            if c.exec(["pg_isready", "-h", "127.0.0.1"])[0] == 0:
                break
            time.sleep(1)
        # The protocol's SSLRequest: the server answers one byte.
        ask(address(c, 5432), bytes([0, 0, 0, 8, 4, 210, 22, 47]), b"N")
    print("tc ok: postgres")


def network():
    if HOST_NETWORK:
        print("tc skipped: a network with names, which host networking has not")
        return
    with Network() as net:
        server = DockerContainer("docker.io/library/redis:7-alpine").with_network(net).with_network_aliases("server")
        client = DockerContainer("docker.io/library/redis:7-alpine").with_network(net)
        with server, client:
            for _ in range(60):
                result = client.exec(["redis-cli", "-h", "server", "ping"])
                if b"PONG" in result[1]:
                    break
                time.sleep(1)
            assert b"PONG" in result[1], result
    print("tc ok: two containers reach each other by name")


def image():
    path = "/tmp/tc-image"
    os.makedirs(path, exist_ok=True)
    with open(f"{path}/Dockerfile", "w") as f:
        f.write('FROM docker.io/library/alpine:3.22\nRUN echo from-testcontainers >/proof\nCMD ["sleep", "300"]\n')
    with DockerImage(path=path, tag="localhost/proof:tc") as built:
        c = DockerContainer(str(built))
        if HOST_NETWORK:
            c = c.with_kwargs(network_mode="host")
        with c:
            assert b"from-testcontainers" in c.exec(["cat", "/proof"])[1]
    print("tc ok: an image built by Testcontainers runs")


def expired(*_):
    raise TimeoutError("the check did not end in 180 s")


# Every check runs and says its own verdict: one that hangs must not hide the others.
signal.signal(signal.SIGALRM, expired)
failed = False
for check in (redis, postgres, network, image):
    signal.alarm(180)
    try:
        check()
    except Exception as e:
        failed = True
        print(f"tc FAILED: {check.__name__}: {type(e).__name__}: {str(e)[:500]}")
    signal.alarm(0)
sys.exit(1 if failed else 0)
