#!/bin/sh
# Cargo rustc-wrapper (.cargo/config.toml): registry/git dependencies go through sccache, workspace
# crates compile incrementally. Gotcha: the harness exports CARGO_INCREMENTAL=0 (it overrides every
# profile/config setting) and sccache refuses -C incremental, so cargo alone can do neither.
# Measured 2026-11-03: rsf-server test build after an edit 26–38 s -> ~8 s.
# Every local rsf_server compile (8–13 GB at opt 2) holds a tools/locked.sh build slot, however cargo
# was started; inside a slot holder it re-enters. RSF_RUSTC_SLOT set = gated already, or a buildbox job.
rustc=$1
shift
case " $* " in
*" --crate-name rsf_server "*)
    [ -z "${RSF_RUSTC_SLOT:-}" ] &&
        RSF_RUSTC_SLOT=held REMOTE_SLOTS=0 LOCK_REMOTE_OK= LOCK_SAME_TREE=$PWD exec "$(dirname "$0")/locked.sh" build "$0" "$rustc" "$@" ;;
esac
case " $* " in
*/.cargo/registry/* | */.cargo/git/*) exec sccache "$rustc" "$@" ;;
esac
out=
prev=
inc=
for a in "$@"; do
    [ "$prev" = --out-dir ] && out=$a
    case $a in incremental=* | -Cincremental=*) inc=1 ;; esac
    prev=$a
done
if [ -n "$out" ] && [ -z "$inc" ]; then
    exec "$rustc" "$@" -C "incremental=$(dirname "$out")/incremental"
fi
exec "$rustc" "$@"
