#!/bin/sh
# Starts the production setup with throw-away secrets and checks it from outside. Needs the images local/api:ci and local/web:ci.
set -eu; cd "$(dirname "$0")"
[ ! -e .env ] || { echo "deploy/.env exists, this looks like a real server"; exit 1; }
trap 'docker compose logs --tail 30 api worker web proxy 2>/dev/null | tail -80 > smoke.log || true; docker compose --profile tools down -v >/dev/null 2>&1 || true; rm -f .env' EXIT
h() { openssl rand -hex 24; }; k() { openssl rand -base64 32; }
umask 077; cat > .env <<EOF
IMAGE_PREFIX=local
VERSION=ci
APP_ENV=production
PUBLIC_URL=https://localhost:18443
HTTP_PORT=18080
HTTPS_PORT=18443
SITE_ADDRESS=localhost
PUBLIC_ORG=example
OWNER_DB_PASSWORD=$(h)
APP_DB_PASSWORD=$(h)
SYSTEM_DB_PASSWORD=$(h)
REDIS_PASSWORD=$(h)
DATA_KEYS=k1:$(k)
INDEX_KEY=$(k)
SIGNING_KEY=$(k)
EOF
docker compose run --rm migrate
docker compose run --rm --entrypoint erp-api api org-create example "Example Office" admin@example.com "Example Admin" > /dev/null
docker compose up -d --wait --wait-timeout 120 proxy web api worker || { docker compose logs --tail 60; exit 1; }
get() { curl -sk --max-time 20 "$@"; }
check() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1: $2, expected $3"; docker compose logs --tail 40 api web proxy; exit 1; fi; }
check "the website opens" "$(get -o /dev/null -w '%{http_code}' https://localhost:18443/)" 200
check "the sign-in page opens" "$(get -o /dev/null -w '%{http_code}' https://localhost:18443/login)" 200
check "the staff app needs a sign-in" "$(get https://localhost:18443/api/v1/auth/me -o /dev/null -w '%{http_code}')" 401
check "http goes to https" "$(get -o /dev/null -w '%{http_code}' http://localhost:18080/)" 308
check "a request from another site is refused" "$(get -o /dev/null -w '%{http_code}' -X POST -H 'origin: https://evil.example' -H 'content-type: application/json' -d '{"email":"a@b.co","password":"x"}' https://localhost:18443/api/v1/auth/login)" 403
check "a wrong sign-in is refused" "$(get -o /dev/null -w '%{http_code}' -X POST -H 'origin: https://localhost:18443' -H 'content-type: application/json' -d '{"email":"admin@example.com","password":"wrong"}' https://localhost:18443/api/v1/auth/login)" 401
check "the API does not run as root" "$(docker compose exec -T api id -u)" 10001
for n in strict-transport-security content-security-policy x-content-type-options; do check "header $n" "$(get -I https://localhost:18443/login | grep -ic "^$n:")" 1; done
if command -v age >/dev/null; then
  b=$(mktemp -d); age-keygen -o "$b/key" 2>/dev/null; made=$(BACKUP_RECIPIENT=$(age-keygen -y "$b/key") sh backup.sh "$b/out")
  age -d -i "$b/key" "$made/database.age" > "$b/db"
  check "the backup holds the tables" "$(docker compose exec -T db pg_restore --list < "$b/db" | grep -c 'TABLE DATA public candidates ')" 1
  check "the backup holds the file folder" "$(age -d -i "$b/key" "$made/files.age" | tar -tf - | head -1)" "./"
  rm -rf "$b"
fi
