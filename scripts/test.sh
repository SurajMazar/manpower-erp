#!/bin/sh
# All backend tests. Compiles once, then runs the test files at the same time: each has its own database.
#   sh scripts/test.sh            everything
#   sh scripts/test.sh security   one file, or every file whose name contains the word
cd "$(dirname "$0")/.." || exit 1
out=.data/test-out; rm -rf "$out"; mkdir -p "$out"
nice cargo test --workspace --no-run --message-format=json 2>"$out/build.err" | node -e '
  let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{for(const l of s.split("\n")){if(!l)continue;const m=JSON.parse(l);if(m.reason==="compiler-message"&&m.message.level==="error")process.stderr.write(m.message.rendered);if(m.executable&&m.profile?.test)console.log(m.target.name+" "+m.executable)}})' > "$out/list" || exit 1
grep -q . "$out/list" || { tail -30 "$out/build.err"; exit 1; }
while read -r name exe; do
  case "$name" in *"$1"*) ;; *) continue ;; esac
  # Cargo runs test programs from their package folder; only the path-relative ones care.
  ( "$exe" > "$out/$name.log" 2>&1; echo $? > "$out/$name.code" ) &
done < "$out/list"
wait
bad=0
for c in "$out"/*.code; do
  n=$(basename "$c" .code)
  if [ "$(cat "$c")" = 0 ]; then echo "ok    $n: $(grep -o '[0-9]* passed' "$out/$n.log")"; else bad=1; echo "FAIL  $n"; grep -vE '^(running|test .* ok|failures:|note:|stack backtrace|---- .*|    [a-z_]+)$|^$' "$out/$n.log"; fi
done
exit $bad
