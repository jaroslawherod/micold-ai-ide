"""Forwards a Unix socket to the fake GitHub (#2816, research R11).

`gh` calls https://api.github.com for a github.com origin. Its `http_unix_socket` setting sends
every request to a socket instead, in plain HTTP. `gh_forward.sh` beside this runs it in a daemon
container: gh_forward.py <socket> <host> <port>
"""

import os
import shutil
import socket
import socketserver
import sys
import threading

path, host, port = sys.argv[1], sys.argv[2], int(sys.argv[3])


class Forward(socketserver.BaseRequestHandler):
    def handle(self):
        with socket.create_connection((host, port)) as upstream:
            up = threading.Thread(target=copy, args=(self.request, upstream), daemon=True)
            up.start()
            copy(upstream, self.request)


def copy(source, target):
    try:
        with source.makefile("rb", buffering=0) as reader, target.makefile("wb", buffering=0) as writer:
            shutil.copyfileobj(reader, writer)
        target.shutdown(socket.SHUT_WR)
    except OSError:
        pass


class Server(socketserver.ThreadingUnixStreamServer):
    daemon_threads = True


if os.path.exists(path):
    os.unlink(path)
Server(path, Forward).serve_forever()
