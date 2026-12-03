#!/bin/sh
set -eu

install -o postgres -g postgres -m 600 /tls/server.key /var/lib/postgresql/server.key
install -o postgres -g postgres -m 644 /tls/server.crt /var/lib/postgresql/server.crt
install -o postgres -g postgres -m 644 /tls/pg_hba.conf /var/lib/postgresql/pg_hba.conf

exec docker-entrypoint.sh postgres \
  -c ssl=on \
  -c ssl_cert_file=/var/lib/postgresql/server.crt \
  -c ssl_key_file=/var/lib/postgresql/server.key \
  -c hba_file=/var/lib/postgresql/pg_hba.conf
