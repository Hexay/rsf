#!/bin/sh
# Cargo rustc-wrapper (.cargo/config.toml): registry/git dependencies go through sccache, workspace
# crates compile incrementally. Gotcha: the harness exports CARGO_INCREMENTAL=0 (it overrides every
# profile/config setting) and sccache refuses -C incremental, so cargo alone can do neither.
# Measured 2026-11-03: rsf-server test build after an edit 26–38 s -> ~8 s.
# Every local rsf_server compile (12–14 GB at opt 2) holds a tools/locked.sh build slot, however cargo
# was started (inside a slot holder it re-enters), and then the one `heavy` lock, re-entry or not: two
# at once in a 32 GB scope thrashed every job 8× (2026-11-23). Order slot -> heavy; only rustc holds heavy.
# RSF_RUSTC_SLOT: held = has the slot, heavy = has both, remote = a buildbox job, remote-heavy = has its heavy lock.
# On buildbox (31 GB, both REMOTE_SLOTS) two overlapping rsf_server rustcs OOM-killed builds (2026-11-25):
# each takes the host's one heavy flock (RSF_REMOTE_HEAVY, tools/remote-build-host.sh); other crates don't.
rustc=$1
shift
case " $* " in
*" --crate-name rsf_server "*)
    slot=${RSF_RUSTC_SLOT:-}
    # the bin target (or its --test harness) peaks at 0.3 GB with its link: no heavy slot (docs/net/LOCKS.md § Re-entry)
    case "$slot ${RSF_LTO:-off} $* " in
    *" --crate-type lib "* | *"/src/lib.rs "* | *" thin "*) ;;
    [hr]*"/src/main.rs "*"--crate-type bin "* | [hr]*"/src/main.rs "*"--test "*) slot=bin ;;
    esac
    case $slot in
    "") "$(dirname "$0")/out-check.sh" rustc-wrap.sh >/dev/null || exit 2
        RSF_OUT_CHECKED=1 RSF_RUSTC_SLOT=held REMOTE_SLOTS=0 LOCK_REMOTE_OK= LOCK_SAME_TREE=$PWD exec "$(dirname "$0")/locked.sh" build "$0" "$rustc" "$@" ;;
    held)
        # a check/clippy (metadata only, up to 13.5 GB) takes a heavy slot too, never a thin one (research/speed/build-memory.md § Budget)
        case " $* " in *" --emit=dep-info,metadata "*)
            RSF_RUSTC_SLOT=heavy LOCK_SAME_TREE= exec "$(dirname "$0")/locked.sh" heavy "$0" "$rustc" "$@" ;; esac
        # thin rustcs take a `thin` slot first, so at most 2 heavy slots run one (tools/locked.sh header)
        [ "${RSF_LTO:-}" = thin ] && RSF_RUSTC_SLOT=thin LOCK_SAME_TREE= exec "$(dirname "$0")/locked.sh" thin "$0" "$rustc" "$@"
        RSF_RUSTC_SLOT=heavy LOCK_SAME_TREE= exec "$(dirname "$0")/locked.sh" heavy "$0" "$rustc" "$@" ;;
    thin)
        # HEAVY_SLOTS>2 only: a thin rustc takes slots 1–2 and holds slots 3+ shared, so no other rustc can take them
        n=${HEAVY_SLOTS:-2} o=$("$(dirname "$0")/out-check.sh" rustc-wrap.sh 2>/dev/null) || exit 2
        set -- env HEAVY_SLOTS=$((n < 2 ? n : 2)) RSF_RUSTC_SLOT=heavy LOCK_SAME_TREE= "$(dirname "$0")/locked.sh" heavy "$0" "$rustc" "$@"
        while [ "$n" -gt 2 ]; do set -- flock -s "$o/.heavy$n.lock" "$@"; n=$((n - 1)); done
        exec "$@" ;;
    remote)
        l=${RSF_REMOTE_HEAVY:-$HOME/rsf-build/heavy.lock}
        # `<epoch> wait|got|done <tree>` lines: how long a heavy rustc queued (RSF_REMOTE_HEAVY_LOG)
        log=${RSF_REMOTE_HEAVY_LOG:-$l.log}
        echo "$(date +%s) wait $PWD" >>"$log"
        RSF_RUSTC_SLOT=remote-heavy exec flock -o "$l" sh -c \
            'echo "$(date +%s) got $PWD" >>"$0"; "$@"; rc=$?; echo "$(date +%s) done $PWD rc=$rc" >>"$0"; exit $rc' \
            "$log" "$0" "$rustc" "$@" ;;
    esac ;;
esac
case " $* " in
*/.cargo/registry/* | */.cargo/git/*) exec sccache "$rustc" "$@" ;;
esac
# Gotcha: rsf_server skips thin-local LTO and builds at O1 in 256 CGUs unless RSF_LTO=thin (wave, archive, full-A/B
# builds): research/speed/build-memory.md § lto, § Edit builds
[ "${RSF_LTO:-}" = thin ] || case " $* " in *" --crate-name rsf_server "*) set -- "$@" -C lto=off -C opt-level=1 -C codegen-units=256 ;; esac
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
