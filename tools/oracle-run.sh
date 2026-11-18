#!/bin/sh
# Generic method oracle: data/oracle/*.toml → one truth-only vanilla boot on world 1000/12345 →
# oracle.<name>.jsonl staged under out/truth-stage/oracle/run, then copied to data/oracle/<name>.jsonl.
# See docs/truth/TRUTH-EXTRACTOR.md § Oracle.
# usage: SERVER_DIR=<private install clone> tools/oracle-run.sh [name…]
#        [IMPORT=0 (stage only)] [ONLY=oracle (more truth dumpers: oracle,curves)] [PORT=28955]
. tools/vanilla-lib.sh
[ -n "${SERVER_DIR:-}" ] || die "SERVER_DIR=<install clone> required (cp -a --reflink=always the build)"
stage=$(realpath -m out/truth-stage/oracle)
mkdir -p "$stage/run" || exit 1
cargo run -q -j 4 -p rsf-vectors --bin oracle -- spec "$stage/spec.json" "$@" || die "oracle spec failed"
rm -f "$stage"/run/oracle.*.jsonl
RSF_ORACLE_IN="$stage/spec.json" DEST="$stage/run" TRUTH_BIN="$stage/bin" SEED=12345 SIZE=1000 \
  PORT="${PORT:-28955}" RSF_TRUTH_ONLY="${ONLY:-oracle}" sh tools/truth-run.sh >"$stage/truth-run.log" 2>&1 ||
  { tail -n 5 "$stage/truth-run.log"; die "truth run failed"; }
grep -o '"oracle\.[^"]*"' "$stage/run/manifest.json" | head -n 20
for f in "$stage"/run/oracle.*.jsonl; do
  [ -f "$f" ] || die "no oracle rows; see $stage/run/manifest.json errors"
  n=${f##*/oracle.}
  echo "$(($(wc -l <"$f") - 1)) rows  ${n%.jsonl}"
  if [ "${IMPORT:-1}" = 1 ]; then cp "$f" "data/oracle/$n" || exit 1; fi
done
