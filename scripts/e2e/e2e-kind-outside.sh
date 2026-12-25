# shellcheck shell=bash
# The stand-ins outside the cluster (#3015, specs/3015-pod-network-policy/research.md R8), for the suites `policy` and `workers`:
# one container beside the kind node, on kind's network, that holds
#
#   203.0.113.10      a public address: TLS on 443 with the fake GitHub behind it, plain HTTP on 80 and 8443
#   172.31.255.10, 192.168.255.10, 100.64.0.10, 169.254.169.254   one address in each blocked range (the last plays the metadata one)
#
# every address with the same three ports, and a route to each in the node. The addresses are also in
# crates/micold-e2e/src/fleet/outside.rs. Sourced, never run; the caller sets CONTAINER_RT and has `say`.
#
#   outside_up <cluster> <fake GitHub image>   starts them, waits until they answer and exports MICOLD_E2E_OUTSIDE_CA, the
#                                              certificate of the throwaway CA that signed the one of 203.0.113.10
#   outside_down <cluster>                     removes the containers, the routes and the certificates

OUTSIDE_PUBLIC=203.0.113.10
OUTSIDE_ADDRESSES=("$OUTSIDE_PUBLIC" 172.31.255.10 192.168.255.10 100.64.0.10 169.254.169.254)
# The image of the web pod in deploy/environments/policy/micold.yaml.
OUTSIDE_IMAGE=docker.io/nginxinc/nginx-unprivileged:1.29-alpine
OUTSIDE_GIT_PORT=8081

# outside_files <dir>: the server's configuration, the CA's certificate and the server's own.
outside_files() {
  local dir="$1"
  openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj "/CN=micold e2e outside CA" \
    -keyout "$dir/ca.key" -out "$dir/ca.crt" 2>/dev/null || return 1
  openssl req -newkey rsa:2048 -nodes -subj "/CN=$OUTSIDE_PUBLIC" -keyout "$dir/tls.key" -out "$dir/tls.csr" 2>/dev/null || return 1
  openssl x509 -req -in "$dir/tls.csr" -CA "$dir/ca.crt" -CAkey "$dir/ca.key" -CAcreateserial -days 2 \
    -extfile <(printf 'subjectAltName=IP:%s\n' "$OUTSIDE_PUBLIC") -out "$dir/tls.crt" 2>/dev/null || return 1
  rm -f "$dir/ca.key" "$dir/ca.srl" "$dir/tls.csr"
  # The container reads them whatever user the runtime maps it to; the key is worth nothing after this run.
  chmod 755 "$dir" && chmod 644 "$dir"/tls.key "$dir"/*.crt || return 1
  cat >"$dir/nginx.conf" <<CONF
pid /tmp/nginx.pid;
events {}
http {
  client_body_temp_path /tmp/body;
  proxy_temp_path /tmp/proxy;
  fastcgi_temp_path /tmp/fastcgi;
  uwsgi_temp_path /tmp/uwsgi;
  scgi_temp_path /tmp/scgi;
  client_max_body_size 0;
  server {
    listen 443 ssl;
    ssl_certificate /outside/tls.crt;
    ssl_certificate_key /outside/tls.key;
    location / {
      proxy_pass http://127.0.0.1:$OUTSIDE_GIT_PORT;
      proxy_set_header Host \$host;
    }
  }
  server {
    listen 80;
    listen 8443;
    location / { return 200 "outside\n"; }
  }
}
CONF
}

outside_up() {
  local cluster="$1" git_image="$2" name="micold-e2e-outside-$1" git_name="micold-e2e-outside-git-$1" ip a add="" i
  outside_down "$cluster"
  OUTSIDE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/micold-outside-XXXXXX")" || return 1
  outside_files "$OUTSIDE_DIR" || { say "the stand-in's certificates could not be made" >&2; return 1; }
  export MICOLD_E2E_OUTSIDE_CA="$OUTSIDE_DIR/ca.crt"
  for a in "${OUTSIDE_ADDRESSES[@]}"; do add+="ip addr add $a/32 dev lo && "; done
  say "starting the stand-ins outside the cluster (${OUTSIDE_ADDRESSES[*]})"
  "$CONTAINER_RT" run -d --name "$name" --network kind --user 0 --cap-add NET_ADMIN -v "$OUTSIDE_DIR:/outside:ro,z" \
    --entrypoint sh "$OUTSIDE_IMAGE" -c "${add}exec nginx -c /outside/nginx.conf -g 'daemon off;'" >/dev/null || return 1
  "$CONTAINER_RT" run -d --name "$git_name" --network "container:$name" --tmpfs /srv/git:mode=1777 --tmpfs /tmp:mode=1777 -e HOME=/tmp \
    "$git_image" --listen "127.0.0.1:$OUTSIDE_GIT_PORT" --repos /srv/git >/dev/null || return 1
  ip="$("$CONTAINER_RT" inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' "$name")" || return 1
  for a in "${OUTSIDE_ADDRESSES[@]}"; do
    "$CONTAINER_RT" exec "$cluster-control-plane" ip route replace "$a/32" via "$ip" || return 1
  done
  for ((i = 0; i < ${OUTSIDE_WAIT:-30}; i++)); do
    "$CONTAINER_RT" exec "$name" sh -c "wget -qO /dev/null http://127.0.0.1/ && wget -qO /dev/null http://127.0.0.1:$OUTSIDE_GIT_PORT/__requests" \
      >/dev/null 2>&1 && return 0
    sleep 1
  done
  say "the stand-ins outside the cluster did not answer:" >&2
  "$CONTAINER_RT" logs --tail 20 "$name" >&2 || true
  "$CONTAINER_RT" logs --tail 20 "$git_name" >&2 || true
  return 1
}

outside_down() {
  local cluster="$1" a
  "$CONTAINER_RT" rm -f "micold-e2e-outside-git-$cluster" "micold-e2e-outside-$cluster" >/dev/null 2>&1 || true
  for a in "${OUTSIDE_ADDRESSES[@]}"; do
    "$CONTAINER_RT" exec "$cluster-control-plane" ip route del "$a/32" >/dev/null 2>&1 || true
  done
  [ -z "${OUTSIDE_DIR:-}" ] || rm -rf "$OUTSIDE_DIR"
  OUTSIDE_DIR=""
}
