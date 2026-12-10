#!/bin/sh
# task stepdiff -- <Type.Method> --input <probe.jsonl#seq | vectors.jsonl[#src] | calldiff.first.json>
#   [--depth N] [--trace TAGS] [--build B] [--fresh]          docs/oracle/STEPDIFF.md
# Everything it writes (overlay, decompiled lines, steps) stays in out/stepdiff/<build>/<fn>/.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
[ $# -ge 1 ] || { sed -n 2,3p "$0" >&2; exit 2; }
f=$1; shift
input='' depth=0 trace=$f build=26139947 fresh=''
while [ $# -gt 0 ]; do
  case $1 in
    --input) input=$2; shift 2 ;;
    --depth) depth=$2; shift 2 ;;
    --trace) trace=$2; shift 2 ;;
    --build) build=$2; shift 2 ;;
    --fresh) fresh=1; shift ;;
    *) echo "stepdiff: unknown arg $1" >&2; exit 2 ;;
  esac
done
[ -n "$input" ] || { echo "stepdiff: --input is required" >&2; exit 2; }
case $input in /*) ;; *) input=${STEPDIFF_CWD:-$(pwd)}/$input ;; esac
dir=$root/out/stepdiff/$build/$f
mkdir -p "$dir"
mo=$root/tools/mono-oracle/target/release/mono-oracle

echo "stepdiff: building mono-oracle"
(cd "$root/tools/mono-oracle" && nice -n 10 cargo build -q --release -j 4)

# 1. vanilla overlay: rebuilt when the fn, depth or build changes, or --fresh
stamp="$build ${f%.*}::${f##*.} $depth"
if [ -n "$fresh" ] || [ "$(cat "$dir/stamp" 2>/dev/null)" != "$stamp" ]; then
  (cd "$root" && task rsre -- steptrace "$build" "${f%.*}::${f##*.}" --depth "$depth" --to "$dir") | tail -n 3
  echo "$stamp" > "$dir/stamp"
fi

# 2. the input vector → $dir/input/<fn>.jsonl
src=$("$mo" steppick "$f" "$input" "$dir" | tail -n 1)
echo "stepdiff: input $src"

# 3. ours, traced, on that one vector (RSF_TRACE_LOCALS changes re-expand that crate: one rebuild)
re=$(printf '%s' "$f" | sed 's/[.]/[.]/g')
file=$(grep -rlE "^[[:space:]]*/// port: $re([( ,]|\$)" "$root"/crates/*/src | head -n 1)
[ -n "$file" ] || { echo "stepdiff: no '/// port: $f' under crates/ (not ported?)" >&2; exit 1; }
crate=$(printf '%s' "${file#"$root"/crates/}" | cut -d/ -f1)
attr=$(awk -v re="^[[:space:]]*/// port: $re([( ,]|\$)" '$0 ~ re {f=1; next} f && !/^[[:space:]]*\/\/\// {print; exit}' "$file")
case $attr in
  *hit*|*port\(*|*'port]'*|*cover*|*trace_locals*) ;;
  *) echo "stepdiff: ${file#"$root"/} has no #[hit]/#[port]/#[cover] on $f: add #[rsf_port::trace_locals] above it for the session" >&2; exit 1 ;;
esac
[ -f "$root/crates/$crate/tests/vectors.rs" ] || { echo "stepdiff: $crate has no vectors test" >&2; exit 1; }
rm -f "$dir/ours.jsonl"
echo "stepdiff: ours ($crate, tracing $trace)"
export RSF_TRACE_LOCALS="$trace" RSF_VECTORS_DIR="$dir/input" RSF_VECTORS="$f" RSF_STEP_OUT="$dir/ours.jsonl" RSF_VECTORS_ALL=1
rel=${file#"$root"/}
if [ "$crate" = rsf-server ] && [ "$trace" = "$f" ] && [ -z "$fresh" ] && arc=$(cd "$root" && tools/traced-at.sh "$rel"); then
  # no build: a master's RSF_TRACE_LOCALS='*' archive with this file unchanged; only $f's own steps kept
  echo "stepdiff: ours from ${arc#"$root"/} (no build)"
  (cd "$root/crates/rsf-server" && LD_LIBRARY_PATH="$(dirname "$arc")${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" "$arc" --nocapture) > "$dir/ours.log" 2>&1 || true
  [ ! -s "$dir/ours.jsonl" ] || (cd "$root" && python3 -I tools/step-filter.py "$dir/ours.jsonl" "$rel" "$f") || exit 1
elif [ "$crate" = rsf-server ]; then
  (cd "$root" && REMOTE_SLOTS=0 tools/locked.sh build nice -n 10 cargo test -q -j 4 --profile sim -p rsf-server --test vectors -- --nocapture) > "$dir/ours.log" 2>&1 || true
else
  (cd "$root" && nice -n 10 cargo test -q -j 4 -p "$crate" --test vectors -- --nocapture) > "$dir/ours.log" 2>&1 || true
fi
[ -s "$dir/ours.jsonl" ] || { echo "stepdiff: ours logged nothing; tail of $dir/ours.log:" >&2; tail -n 15 "$dir/ours.log" >&2; exit 1; }

# 4. vanilla through the overlay, and the diff
RSF_MONO_MANAGED="$dir/managed" "$mo" stepdiff "$f" "$dir"
