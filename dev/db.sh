#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

if [ -n "${DATABUNTU_CONTAINER_ENGINE:-}" ]; then
  engine=$DATABUNTU_CONTAINER_ENGINE
elif command -v podman >/dev/null 2>&1; then
  engine=podman
elif command -v docker >/dev/null 2>&1; then
  engine=docker
else
  echo "error: neither podman nor docker is installed" >&2
  exit 1
fi

compose() {
  "$engine" compose -f compose.yml "$@"
}

container_health() {
  "$engine" inspect -f '{{.State.Health.Status}}' "$1" 2>/dev/null || echo missing
}

wait_healthy() {
  local ids
  ids=$(compose ps -q)
  [ -n "$ids" ] || { echo "error: no containers running" >&2; return 1; }
  for _ in $(seq 1 120); do
    local all_healthy=true
    for id in $ids; do
      [ "$(container_health "$id")" = healthy ] || all_healthy=false
    done
    if $all_healthy; then
      echo "databases healthy"
      return 0
    fi
    sleep 2
  done
  echo "error: databases did not become healthy in time" >&2
  compose ps >&2
  return 1
}

case "${1:-}" in
  up) ./tls/gen-cert.sh && compose up -d && wait_healthy ;;
  down) compose down -v ;;
  wait) wait_healthy ;;
  psql) shift; compose exec "${1:-pg17}" psql -U databuntu -d databuntu "${@:2}" ;;
  *) echo "usage: dev/db.sh {up|down|wait|psql [pg16|pg17] [psql args]}" >&2; exit 2 ;;
esac
