#!/usr/bin/env bash
# Close this checkout's own buildbox ssh masters (tools/remote-build.sh rbuild-<checkout>-%C, tools/remote-gate.sh
# rgate-…), via `ssh -O exit`. Never kill an ssh mux by pid: other checkouts' builds may be using theirs.
# A master that won't exit: tell main its pid and socket.
# usage: tools/rbuild-close.sh   (from the checkout; RBUILD_HOST overrides buildbox)
set -uo pipefail
top=$(git rev-parse --show-toplevel) || exit 2
host=${RBUILD_HOST:-buildbox}
for k in rbuild rgate; do
  cm=${XDG_RUNTIME_DIR:-/tmp}/$k-$(basename "$top")-%C
  ssh -o BatchMode=yes -o ControlPath="$cm" -O check "$host" 2>/dev/null || continue
  ssh -o BatchMode=yes -o ControlPath="$cm" -O exit "$host" 2>/dev/null && echo "rbuild-close: closed $k master of $(basename "$top")"
done
exit 0
