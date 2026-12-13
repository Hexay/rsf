#!/usr/bin/env bash
# tools/replay_inputs.py on a toy workspace: replay -> rsf-server (build script) -> rsf-unity, botfarm -> rsf-net,
# rsf-client a dev-dependency of rsf-server, rsf-game unrelated. Sourced by tools/wave-tools-test.sh (needs $wt, $d, check).
r=$d-inputs
rm -rf "${r:?}" && mkdir -p "$r/tools/oracle" "$r/data" || exit 2
gr() { git -C "$r" "$@"; }
gr init -q -b master && gr config user.email t@t && gr config user.name t
cp "$wt/tools/replay_inputs.py" "$r/tools/"
# the repo's cargo: the build dir's layout differs between versions
cp "$wt/rust-toolchain.toml" "$r/"
printf '[workspace]\nresolver = "3"\nmembers = ["crates/*", "tools/replay", "tools/botfarm"]\n\n[profile.sim]\ninherits = "dev"\n' >"$r/Cargo.toml"
rcrate() { # rcrate <dir> <lib|main> [<section> <dep>]…
  local dir=$1 kind=$2 n=${1##*/}; shift 2
  mkdir -p "$r/$dir/src" && { [ "$kind" = lib ] && echo 'pub fn f() {}' || echo 'fn main() {}'; } >"$r/$dir/src/$kind.rs"
  printf '[package]\nname = "%s"\nversion = "0.1.0"\nedition = "2024"\n' "$n" >"$r/$dir/Cargo.toml"
  while [ $# -gt 0 ]; do printf '\n[%s]\n%s = { path = "../../crates/%s" }\n' "$1" "$2" "$2" >>"$r/$dir/Cargo.toml"; shift 2; done
}
rcrate crates/rsf-unity lib; rcrate crates/rsf-net lib; rcrate crates/rsf-client lib; rcrate crates/rsf-game lib
rcrate crates/rsf-server lib dependencies rsf-unity dev-dependencies rsf-client
echo 'fn main() { rsf_server::f() }' >"$r/crates/rsf-server/src/main.rs"
rcrate tools/replay main dependencies rsf-server; rcrate tools/botfarm main dependencies rsf-net
echo 'fn main() { println!("cargo:rerun-if-changed=build.rs"); }' >"$r/crates/rsf-server/build.rs"
echo x >"$r/tools/oracle/a.py"; echo x >"$r/data/a.txt"; echo x >"$r/tools/rustc-wrap.sh"
printf '/target\n/out\n' >"$r/.gitignore"
(cd "$r" && cargo generate-lockfile -q --offline) && gr add -A && gr commit -q -m base
ri() { (cd "$r" && CARGO_NET_OFFLINE=true python3 -I tools/replay_inputs.py "$@"); }
edits() { # edits <path>: touched's verdict on an edit of that file alone
  local rc
  mkdir -p "$(dirname "$r/$1")" && echo '# x' >>"$r/$1"; ri touched HEAD; rc=$?
  gr checkout -q -- . && gr clean -qfd
  return $rc
}
for f in crates/rsf-server/src/lib.rs crates/rsf-unity/src/lib.rs crates/rsf-client/src/lib.rs crates/rsf-net/src/lib.rs \
  tools/replay/src/main.rs crates/rsf-unity/table.bin Cargo.lock .cargo/config.toml data/surface/1/surface.json data/vectors/new.tsv tools/rustc-wrap.sh; do
  check "replay inputs: $f counts" 0 edits "$f"
done
for f in tools/oracle/a.py data/a.txt data/vectors/A.B.jsonl crates/rsf-game/src/lib.rs; do check "replay inputs: $f doesn't" 3 edits "$f"; done
check "replay inputs: a missing base is no 3 (prepush builds)" 1 ri touched nosuch
rbuild() { (cd "$r" && env -u RUSTC_WRAPPER CARGO_TARGET_DIR="$r/target" CARGO_BUILD_BUILD_DIR="$r/target" cargo build -q --offline --profile sim -p replay -p botfarm -p rsf-server); }
rbuild
check "replay inputs: outside is empty on a plain build" 0 ri outside target/sim
echo 'pub const A: &str = include_str!("../../../data/a.txt");' >>"$r/crates/rsf-unity/src/lib.rs"; rbuild
check "replay inputs: a literal include_str! counts by itself" 0 ri outside target/sim
gr commit -q -am include; echo x >>"$r/data/a.txt"
check "replay inputs: ... and an edit of the included file is one" 0 test "$(ri touched HEAD)" = data/a.txt
gr checkout -q -- . && gr checkout -q HEAD~1 -- crates
echo 'pub const A: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/a.txt"));' >>"$r/crates/rsf-server/src/lib.rs"; rbuild
check "replay inputs: outside fails on a computed include_str! of a tracked file elsewhere (a lib whose bin has its name)" 1 ri outside target/sim
check "replay inputs: ... and names it" 0 bash -c "cd '$r' && CARGO_NET_OFFLINE=true python3 -I tools/replay_inputs.py outside target/sim | grep -q ' data/a.txt$'"
gr checkout -q -- .; rbuild
check "replay inputs: ... and passes once it is gone" 0 ri outside target/sim
sed -i 's#build.rs#../../tools/oracle#' "$r/crates/rsf-server/build.rs"; rbuild
check "replay inputs: outside fails on a build script's rerun-if-changed elsewhere" 1 ri outside target/sim
check "replay inputs: no dep-info is a failure" 1 ri outside nosuch
rm -rf "${r:?}"
unset -f gr rcrate ri edits rbuild
