#!/usr/bin/env bash
# Regenerate the rsf-io emit pilot (out/emit/rsf-io, untracked) against src/emit's binding; summary on stdout.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
task rsre -- emit 26139947 --crate rsf-io --bind crates/rsf-io/src/emit --bind-type "crate::emit::bind::IoCx<'_>" > out/emit/run.log 2>&1 || { tail -n 20 out/emit/run.log; exit 1; }
grep -vE '^task:|^Build succeeded|Warning\(s\)|Error\(s\)|Time Elapsed|^$' out/emit/run.log | tail -n "${TAIL:-40}"
