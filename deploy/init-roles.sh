#!/bin/bash
# Runs once, when the database folder is empty. The application never connects as the owner.
set -euo pipefail
: "${APP_DB_PASSWORD:?}" "${SYSTEM_DB_PASSWORD:?}"
psql -v ON_ERROR_STOP=1 -v app="$APP_DB_PASSWORD" -v sys="$SYSTEM_DB_PASSWORD" --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" <<'SQL'
create role erp_app login password :'app';
create role erp_system login password :'sys';
SQL
