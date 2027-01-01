#!/bin/sh
# Restores a backup into an EMPTY database and an EMPTY folder. It never writes over existing data.
#   sh scripts/restore.sh <backup folder> <private key file> <database url> <files folder>
set -eu; umask 077
[ $# = 4 ] || { sed -n '2,3p' "$0"; exit 1; }
from=$1; key=$2; url=$3; files=$4
PGBIN="${PGBIN:-/opt/homebrew/opt/postgresql@16/bin}"; [ -x "$PGBIN/pg_restore" ] || PGBIN="$(dirname "$(command -v pg_restore)")"
(cd "$from" && shasum -a 256 -c --quiet SHA256SUMS) || { echo "The backup is damaged"; exit 1; }
[ "$("$PGBIN/psql" "$url" -Atc "select count(*) from pg_tables where schemaname='public'")" = 0 ] || { echo "The target database is not empty"; exit 1; }
mkdir -p "$files"; [ -z "$(ls -A "$files")" ] || { echo "The target folder is not empty"; exit 1; }
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
age -d -i "$key" -o "$tmp/db" "$from/database.age"
"$PGBIN/pg_restore" --no-owner --exit-on-error --single-transaction --dbname="$url" "$tmp/db"
if [ -f "$from/files.age" ]; then age -d -i "$key" -o "$tmp/files" "$from/files.age"; tar -C "$files" -xf "$tmp/files"; fi
echo "restored $(basename "$from")"
