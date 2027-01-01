#!/bin/sh
# Fails if a value from the local .env file is in any tracked or staged file. Prints names, never values.
cd "$(dirname "$0")/.." || exit 1
[ -f .env ] || { echo "no .env, nothing to compare"; exit 0; }
bad=0
while IFS='=' read -r name value; do
  case "$name" in ''|\#*) continue ;; esac
  # The secret part of a connection string is its password, of a keyring the key after the id.
  case "$value" in
    postgres://*:*@*) value=$(printf %s "$value" | sed 's|^postgres://[^:]*:\([^@]*\)@.*|\1|') ;;
    postgres://*) continue ;;
    k[0-9]*:*) value=${value#*:} ;;
  esac
  # Addresses and names are documented defaults, not secrets.
  case "$name" in OIDC_ISSUER|CAPTCHA_VERIFY_URL|PUBLIC_URL|REDIS_URL|APP_ENV|API_BIND|PUBLIC_ORG|STORAGE_DIR) continue ;; esac
  [ ${#value} -ge 8 ] || continue
  if git grep -qF --cached -e "$value"; then echo "FOUND: the value of $name"; bad=1; fi
done < .env
[ $bad = 0 ] && echo "no local secret is in the index"
exit $bad
