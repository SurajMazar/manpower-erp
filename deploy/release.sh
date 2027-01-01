#!/bin/sh
# Runs on the server: sh release.sh 1.4.0. Backs up, updates the database, starts the version, and goes back if it is not healthy.
set -eu; cd "$(dirname "$0")"
new=${1:?version}; case "$new" in *[!0-9A-Za-z._-]*) echo "not a version"; exit 1 ;; esac
old=$(sed -n 's/^VERSION=//p' .env)
use() { sed "s/^VERSION=.*/VERSION=$1/" .env > .env.new && chmod 600 .env.new && mv .env.new .env; }
healthy() { docker compose up -d --remove-orphans --wait --wait-timeout 120 proxy web api worker; }
[ -z "${BACKUP_COMMAND:-}" ] || sh -c "$BACKUP_COMMAND"
use "$new"
docker compose pull -q proxy web api || { use "$old"; exit 1; }
# Migrations only ever add, so the previous version keeps working with the newer database.
docker compose run --rm migrate || { use "$old"; exit 1; }
if healthy; then echo "version $new is running"; exit 0; fi
echo "version $new is not healthy"; docker compose logs --tail 40 api web
[ -n "$old" ] || exit 1
use "$old"; healthy && echo "went back to $old"; exit 1
