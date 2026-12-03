#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

if [ -s server.crt ] && [ -s server.key ]; then
  exit 0
fi

openssl req -x509 -newkey rsa:2048 -nodes -days 3650 \
  -subj "/CN=localhost" \
  -addext "subjectAltName=DNS:localhost,IP:127.0.0.1" \
  -keyout server.key -out server.crt >/dev/null 2>&1
chmod 600 server.key
echo "generated self-signed certificate in dev/tls/"
