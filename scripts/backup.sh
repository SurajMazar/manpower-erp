#!/bin/sh
# Encrypted backup of the database and the local file storage.
#   BACKUP_RECIPIENT=age1… sh scripts/backup.sh [folder]
# The server only needs the public key. Keep the private key somewhere else: whoever takes over the server
# can then not read older backups. Objects in S3, R2 or GCS are not copied: turn on versioning there.
set -eu; umask 077
cd "$(dirname "$0")/.."
val() { v=$(printenv "$1" || true); [ -n "$v" ] || v=$(sed -n "s|^$1=||p" .env 2>/dev/null | head -1); printf %s "$v"; }
PGBIN="${PGBIN:-/opt/homebrew/opt/postgresql@16/bin}"; [ -x "$PGBIN/pg_dump" ] || PGBIN="$(dirname "$(command -v pg_dump)")"
to="${1:-$(val BACKUP_DIR)}"; to="${to:-.data/backups}"; key=$(val BACKUP_RECIPIENT); url=$(val DATABASE_OWNER_URL); files=$(val STORAGE_DIR); keep=$(val BACKUP_KEEP_DAYS); keep="${keep:-35}"
case "$key" in age1*) ;; *) echo "Set BACKUP_RECIPIENT to an age public key (age-keygen -o backup.key)"; exit 1 ;; esac
case "$keep" in *[!0-9]*) echo "BACKUP_KEEP_DAYS has to be a number"; exit 1 ;; esac
name="erp-$(date -u +%Y%m%dT%H%M%SZ)"; work="$to/.$name.part"; mkdir -p "$work"; trap 'rm -rf "$work"' EXIT
# A pipe hides the failure of its first command, so each part is written in full before it is encrypted.
"$PGBIN/pg_dump" --format=custom --no-owner --dbname="$url" --file="$work/db"
age -r "$key" -o "$work/database.age" "$work/db"; rm -f "$work/db"
if [ -d "$files" ]; then tar -C "$files" -cf "$work/files" .; age -r "$key" -o "$work/files.age" "$work/files"; rm -f "$work/files"; fi
(cd "$work" && shasum -a 256 ./*.age > SHA256SUMS)
mv "$work" "$to/$name"; trap - EXIT
# Only folders that this script made are ever removed.
find "$to" -maxdepth 1 -type d -name 'erp-20*T*Z' -mtime "+$keep" -exec rm -rf {} +
echo "$to/$name"
