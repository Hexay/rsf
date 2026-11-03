#!/bin/sh
# Cargo rustc-wrapper (.cargo/config.toml): registry/git dependencies go through sccache, workspace
# crates compile incrementally. Gotcha: the harness exports CARGO_INCREMENTAL=0 (it overrides every
# profile/config setting) and sccache refuses -C incremental, so cargo alone can do neither.
# Measured 2026-11-03: rsf-server test build after an edit 26–38 s -> ~8 s.
rustc=$1
shift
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
