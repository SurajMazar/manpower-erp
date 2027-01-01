#!/bin/sh
# Proves that a backup can be used: backs up, restores into a new database, compares every table, checks the ledger and the stored files.
#   sh scripts/restore-drill.sh        Uses a throw-away key and removes what it made.
set -eu; cd "$(dirname "$0")/.."
PGBIN="${PGBIN:-/opt/homebrew/opt/postgresql@16/bin}"; [ -x "$PGBIN/psql" ] || PGBIN="$(dirname "$(command -v psql)")"; export PGBIN
val() { v=$(printenv "$1" || true); [ -n "$v" ] || v=$(sed -n "s|^$1=||p" .env 2>/dev/null | head -1); printf %s "$v"; }
url=$(val DATABASE_OWNER_URL); base=${url%/*}; db="erp_drill_$$"; tmp=$(mktemp -d)
# The checks below use the same names for the roles, so only the database at the end of each address changes.
swap() { u=$(val "$1"); printf '%s/%s' "${u%/*}" "$db"; }
trap '"$PGBIN/psql" -q "$base/postgres" -c "drop database if exists $db" >/dev/null 2>&1 || true; rm -rf "$tmp"' EXIT
t0=$(date +%s); age-keygen -o "$tmp/key" 2>/dev/null; pub=$(age-keygen -y "$tmp/key")
made=$(BACKUP_RECIPIENT="$pub" sh scripts/backup.sh "$tmp/backups"); t1=$(date +%s)
"$PGBIN/psql" -q "$base/postgres" -c "create database $db"
sh scripts/restore.sh "$made" "$tmp/key" "$base/$db" "$tmp/files"; t2=$(date +%s)
count='select string_agg(format($$select %L as t, count(*) from %I$$, tablename, tablename), $$ union all $$) || $$ order by 1$$ from pg_tables where schemaname = $$public$$'
# Sign-ins, jobs and logs of a running system go on during the drill.
for d in "$url" "$base/$db"; do "$PGBIN/psql" "$d" -Atc "$("$PGBIN/psql" "$d" -Atc "$count")" | grep -vE '^(jobs|job_runs|sessions|audit_logs|notifications|schedules|worker_heartbeats|auth_[a-z]*|idempotency_keys)\|' > "$tmp/$(basename "$d").txt"; done
diff "$tmp/$(basename "$url").txt" "$tmp/$db.txt" > "$tmp/diff" || { echo "FAIL  the restored tables differ"; cat "$tmp/diff"; exit 1; }
echo "ok    $(wc -l < "$tmp/$db.txt" | tr -d ' ') tables hold the same number of rows"
api="${ERP_API:-target/debug/erp-api}"; app=$(swap DATABASE_URL); sys=$(swap DATABASE_SYSTEM_URL)
export DATABASE_OWNER_URL="$base/$db" DATABASE_URL="$app" DATABASE_SYSTEM_URL="$sys" STORAGE_DIR="$tmp/files"
for c in check-ledger check-files; do if "$api" "$c" > "$tmp/out" 2>&1; then echo "ok    $(tail -1 "$tmp/out")"; else echo "FAIL  $c"; tail -3 "$tmp/out"; exit 1; fi; done
# The copy has to be protected like the original.
n=$("$PGBIN/psql" "$base/$db" -Atc "select count(*) from pg_class where relrowsecurity and relnamespace = 'public'::regnamespace"); m=$("$PGBIN/psql" "$url" -Atc "select count(*) from pg_class where relrowsecurity and relnamespace = 'public'::regnamespace")
[ "$n" = "$m" ] && [ "$n" -gt 0 ] || { echo "FAIL  row protection is missing after the restore"; exit 1; }; echo "ok    $n tables keep their row protection"
# A damaged file must be noticed, and a filled database must be refused.
if sh scripts/restore.sh "$made" "$tmp/key" "$base/$db" "$tmp/files2" >/dev/null 2>&1; then echo "FAIL  a filled database was accepted"; exit 1; fi; echo "ok    a database with data is refused"
printf x >> "$made/database.age"; if sh scripts/restore.sh "$made" "$tmp/key" "$base/$db" "$tmp/files3" 2>/dev/null | grep -q damaged; then echo "ok    a damaged backup is refused"; else echo "FAIL  damage was not noticed"; exit 1; fi
echo "backup $((t1 - t0)) s, restore $((t2 - t1)) s"
