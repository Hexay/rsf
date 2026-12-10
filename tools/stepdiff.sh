#!/bin/sh
# task stepdiff -- <Type.Method[(Sig)]> --input <probe.jsonl#seq | vectors.jsonl[#src] | calldiff.first.json>
#   [--depth N] [--trace TAGS] [--build B] [--fresh] [--dry]          docs/oracle/STEPDIFF.md
# Everything it writes (overlay, decompiled lines, steps) stays in out/stepdiff/<build>/<fn>/.
# --dry: pick the input and build the overlay, then stop (tools/stepdiff-test.sh).
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
[ $# -ge 1 ] || { sed -n 2,3p "$0" >&2; exit 2; }
f=$1; shift
# `Type.Method(System.Boolean)`: the signature picks a vanilla overload; vectors and port tags use the bare name
case $f in *\(*) sig="(${f#*\(}"; f=${f%%\(*} ;; *) sig='' ;; esac
input='' depth=0 trace=$f build=26139947 fresh='' dry=''
while [ $# -gt 0 ]; do
  case $1 in
    --input) input=$2; shift 2 ;;
    --depth) depth=$2; shift 2 ;;
    --trace) trace=$2; shift 2 ;;
    --build) build=$2; shift 2 ;;
    --fresh) fresh=1; shift ;;
    --dry) dry=1; shift ;;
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

# 1. the input vector → $dir/input/<fn>.jsonl. Nothing from an earlier run survives a failed pick.
rm -rf "$dir/input" "$dir/ours.jsonl"
picked=$("$mo" steppick "$f" "$input" "$dir") || { echo "stepdiff: no input picked from $input" >&2; exit 1; }
src=$(printf '%s\n' "$picked" | tail -n 1)
[ -s "$dir/input/$f.jsonl" ] || { echo "stepdiff: steppick wrote no $dir/input/$f.jsonl" >&2; exit 1; }
echo "stepdiff: input $src"

# 2. vanilla overlay, keyed by fn, overload, depth, build, the input vector and rsre's source
steptrace() {
  (cd "$root" && task rsre -- steptrace "$build" "$1" --depth "$depth" --to "$dir") 2> "$dir/steptrace.err" | tail -n 3
  ! grep -qE "^(ambiguous|no method key)" "$dir/steptrace.err"
}
# overloads of a bare name: the one whose parameter count is the vector's arg count
overload() {
  n=$(jq -s '.[0].args | length' "$dir/input/$f.jsonl")
  sed -n 's/^  //p' "$dir/steptrace.err" | while read -r k; do
    p=${k#*\(}; p=${p%\)}
    [ "$([ -z "$p" ] && echo 0 || echo $(( $(printf '%s' "$p" | tr -cd , | wc -c) + 1 )))" = "$n" ] && echo "$k"
  done
}
key="${f%.*}::${f##*.}$sig"
vec=$(sha256sum < "$dir/input/$f.jsonl" | cut -c1-16)
rsre=$(cd "$root" && { git rev-parse HEAD:tools/rsre; git diff HEAD -- tools/rsre; } | sha256sum | cut -c1-16)
stamp="$build $key $depth vec=$vec rsre=$rsre"
if [ -n "$fresh" ] || [ "$(cat "$dir/stamp" 2>/dev/null)" != "$stamp" ] || ! [ -s "$dir/sites.json" ] || ! [ -d "$dir/managed" ]; then
  rm -f "$dir/stamp"
  if ! steptrace "$key"; then
    picks=$(if [ -z "$sig" ] && grep -q "^ambiguous" "$dir/steptrace.err"; then overload; fi)
    [ "$(printf '%s\n' "$picks" | grep -c .)" = 1 ] || { cat "$dir/steptrace.err" >&2; echo "stepdiff: pass the overload as Type.Method(Sig)" >&2; exit 1; }
    echo "stepdiff: overload $picks (the vector's arg count)"
    steptrace "$picks" || { cat "$dir/steptrace.err" >&2; exit 1; }
  fi
  [ -s "$dir/sites.json" ] && [ -d "$dir/managed" ] || { echo "stepdiff: steptrace built no overlay in $dir" >&2; exit 1; }
  echo "$stamp" > "$dir/stamp"
  echo "stepdiff: overlay built ($stamp)"
else
  echo "stepdiff: overlay reused ($stamp)"
fi
[ -z "$dry" ] || exit 0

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
osrc=$(jq -r '.src' "$dir/ours.jsonl" | sort -u)
[ "$osrc" = "$src" ] || { echo "stepdiff: ours ran on '$osrc', not the picked $src" >&2; exit 1; }

# 4. vanilla through the overlay, and the diff
RSF_MONO_MANAGED="$dir/managed" "$mo" stepdiff "$f" "$dir"
