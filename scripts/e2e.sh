#!/bin/sh
# Browser tests against a complete, freshly seeded system: sh scripts/e2e.sh [playwright arguments]
# Starts what is not running yet and stops only what it started.
set -eu; cd "$(dirname "$0")/.."; ROOT=$PWD; started=""
stop() { for p in $started; do kill "$p" 2>/dev/null || true; done; }; trap stop EXIT INT TERM
up() { curl -sf -o /dev/null "$1"; }
wait_for() { i=0; until up "$1"; do i=$((i + 1)); [ $i -lt 120 ] || { echo "$1 did not start"; tail -30 "$2"; exit 1; }; sleep 0.5; done; }
mkdir -p .data
# In CI the database and Redis are services, and the addresses come from the environment.
[ -n "${DATABASE_URL:-}" ] || sh scripts/services.sh start
API="${ERP_API:-target/debug/erp-api}"; [ -x "$API" ] || cargo build -p erp-api
if ! up http://127.0.0.1:3210/readyz; then
  "$API" migrate; "$API" demo-seed
  "$API" serve --with-worker > .data/e2e-api.log 2>&1 & started="$started $!"; wait_for http://127.0.0.1:3210/readyz .data/e2e-api.log
  [ -n "${SKIP_DEMO_DATA:-}" ] || node scripts/demo-data.mjs
fi
if ! up http://127.0.0.1:3220/login; then
  W=apps/web/.next/standalone/apps/web; [ -f $W/server.js ] || pnpm --filter @erp/web build
  mkdir -p $W/.next; cp -R apps/web/.next/static $W/.next/; cp -R apps/web/public $W/
  (cd $W && PORT=3220 HOSTNAME=127.0.0.1 PUBLIC_URL=http://localhost:3220 API_URL=http://127.0.0.1:3210 exec node server.js > "$ROOT/.data/e2e-web.log" 2>&1) & started="$started $!"; wait_for http://127.0.0.1:3220/login .data/e2e-web.log
fi
if ! nc -z 127.0.0.1 "${MAIL_PORT:-2525}" 2>/dev/null; then node apps/web/e2e/mail.mjs > .data/e2e-mail.log 2>&1 & started="$started $!"; fi
cd apps/web && npx playwright test "$@"
