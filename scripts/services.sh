#!/bin/sh
# Project-local PostgreSQL (54331) and Redis (6391) inside .data. Never touches system-wide servers.
set -e
export LC_ALL=C
cd "$(dirname "$0")/.."
PGBIN="${PGBIN:-/opt/homebrew/opt/postgresql@16/bin}"
[ -x "$PGBIN/initdb" ] || PGBIN="$(dirname "$(command -v initdb)")"
D="$PWD/.data/pg"; PORT=54331; RPORT=6391; REDIS="$PWD/.data/bin/redis-server"
key() { openssl rand -base64 32; }
ensure_env() {
  [ -f .env ] && return
  sed "s|APP_DB_PASSWORD|$(openssl rand -hex 16)|; s|SYSTEM_DB_PASSWORD|$(openssl rand -hex 16)|; s|^DATA_KEYS=.*|DATA_KEYS=k1:$(key)|; s|^INDEX_KEY=.*|INDEX_KEY=$(key)|; s|^SIGNING_KEY=.*|SIGNING_KEY=$(key)|; s|^BACKUP_KEY=.*|BACKUP_KEY=$(key)|; s|^DEMO_PASSWORD=.*|DEMO_PASSWORD=Demo-$(openssl rand -hex 8)|" .env.example > .env
  chmod 600 .env; echo "created .env"
}
pw() { sed -n "s|^$1=postgres://[a-z_]*:\([^@]*\)@.*|\1|p" .env; }
q() { "$PGBIN/psql" -q -h 127.0.0.1 -p $PORT -U erp_owner -d postgres -Atc "$1"; }
case "$1" in
  start)
    mkdir -p .data/bin .data/redis; ensure_env
    [ -d "$D" ] || "$PGBIN/initdb" -D "$D" -U erp_owner --auth-local=trust --auth-host=trust -E UTF8 --locale=C >/dev/null
    "$PGBIN/pg_ctl" -D "$D" status >/dev/null 2>&1 || "$PGBIN/pg_ctl" -D "$D" -l .data/pg.log -w -o "-p $PORT -k '' -c listen_addresses=127.0.0.1 -c max_connections=200" start >/dev/null
    for r in erp_app:DATABASE_URL erp_system:DATABASE_SYSTEM_URL; do
      q "do \$\$ begin if not exists (select 1 from pg_roles where rolname='${r%%:*}') then create role ${r%%:*} login; end if; end \$\$; alter role ${r%%:*} password '$(pw ${r#*:})';"
    done
    for db in erp erp_test; do [ "$(q "select 1 from pg_database where datname='$db'")" = 1 ] || q "create database $db"; done
    [ -x "$REDIS" ] || { echo "building Redis (first run only)"; node scripts/fetch-redis.mjs "$REDIS"; }
    if ! "$PWD/.data/bin/redis-server" --version >/dev/null 2>&1; then echo "redis binary is not usable"; exit 1; fi
    if [ ! -f .data/redis/pid ] || ! kill -0 "$(cat .data/redis/pid)" 2>/dev/null; then
      "$REDIS" --port $RPORT --bind 127.0.0.1 --daemonize yes --dir "$PWD/.data/redis" --pidfile "$PWD/.data/redis/pid" --logfile "$PWD/.data/redis/log" --save "" >/dev/null
    fi
    echo "postgres on $PORT, redis on $RPORT" ;;
  stop)
    "$PGBIN/pg_ctl" -D "$D" -m fast stop || true
    [ -f .data/redis/pid ] && kill "$(cat .data/redis/pid)" || true ;;
  *) echo "usage: services.sh start|stop"; exit 1 ;;
esac
