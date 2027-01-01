#!/bin/sh
# Encrypted backup of the Compose setup: BACKUP_RECIPIENT=age1… sh backup.sh /path/to/backups. Needs `age` on the server.
# The path should be a mounted disk or a folder that is copied to another place afterwards.
set -eu; umask 077; cd "$(dirname "$0")"
to=${1:?folder}; key=${BACKUP_RECIPIENT:?the public key of age}; name="erp-$(date -u +%Y%m%dT%H%M%SZ)"; work="$to/.$name.part"
mkdir -p "$work"; trap 'rm -rf "$work"' EXIT
docker compose exec -T db pg_dump -U erp_owner -d erp --format=custom --no-owner > "$work/db"
age -r "$key" -o "$work/database.age" "$work/db"; rm -f "$work/db"
docker compose exec -T api tar -C /data/files -cf - . > "$work/files"
age -r "$key" -o "$work/files.age" "$work/files"; rm -f "$work/files"
(cd "$work" && sha256sum ./*.age > SHA256SUMS)
mv "$work" "$to/$name"; trap - EXIT
find "$to" -maxdepth 1 -type d -name 'erp-20*T*Z' -mtime "+${BACKUP_KEEP_DAYS:-35}" -exec rm -rf {} +
echo "$to/$name"
