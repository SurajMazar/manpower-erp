#!/bin/sh
# One backend test file, short output: sh scripts/rt.sh accounting [filter]
cd "$(dirname "$0")/.." || exit 1
f=$1; shift
nice cargo test -p erp-api --test "$f" -- "$@" 2>&1 | grep -vE '^(running|failures:|note:|stack backtrace|---- .* ----|    [a-z_]+$|$)|Compiling|Finished|Running|BACKTRACE|to rerun pass'
