# Linux vanilla RustDedicated helpers, sourced by tools/*-run.sh (POSIX sh).
# SERVER_DIR: the install (default /srv/agents/work/rust-builds/<build>, from DepotDownloader —
# see docs/truth/LINUX-INSTALL.md).

SERVER_DIR=${SERVER_DIR:-/srv/agents/work/rust-builds/26139947}

die() { echo "$0: $*" >&2; exit 1; }

# The install's build id: BUILD.txt (DepotDownloader installs) or appmanifest_258550.acf (steamcmd).
vanilla_build() {
  if [ -f "$SERVER_DIR/BUILD.txt" ]; then
    sed -n 's/^buildid \([0-9]*\)$/\1/p' "$SERVER_DIR/BUILD.txt"
  else
    for acf in "$SERVER_DIR/../../appmanifest_258550.acf" "$SERVER_DIR/steamapps/appmanifest_258550.acf"; do
      [ -f "$acf" ] && sed -n 's/.*"buildid"[[:space:]]*"\([0-9]*\)".*/\1/p' "$acf" && return
    done
    echo unknown
  fi
}

# Refuse to touch an install a server is running from (deploys swap its HarmonyMods).
vanilla_check_idle() {
  for p in /proc/[0-9]*; do
    [ "$(readlink "$p/exe" 2>/dev/null)" = "$(realpath "$SERVER_DIR/RustDedicated")" ] &&
      die "a RustDedicated from $SERVER_DIR is running (pid ${p#/proc/})"
  done
  return 0
}

# Prints the path of the built loopback-bind.c, one file per source hash.
vanilla_loopback_shim() {
  root=$(git rev-parse --show-toplevel) || return 1
  src=$root/tools/loopback-bind.c
  so=$root/out/bin/loopback-bind-$(sha256sum "$src" | cut -c1-12).so
  [ -f "$so" ] || { mkdir -p "$root/out/bin" && cc -shared -fPIC -O2 -Wall -Werror -o "$so.$$" "$src" -ldl && mv "$so.$$" "$so"; } || return 1
  echo "$so"
}

# VANILLA_WRAP: a command the server execs under (e.g. `gdb -batch -x F --args`; yama ptrace_scope 1 allows a parent).
# vanilla_start LOG ARGS... — backgrounds the server; sets VANILLA_PID. stdin is ignored by the
# Linux server unless a TTY: send console commands over web RCON (+rcon.web 1).
# Vanilla listens on every interface by default: the convars before ARGS and loopback-bind.c (query port) keep it on loopback.
vanilla_start() {
  log=$1; shift
  [ -x "$SERVER_DIR/RustDedicated" ] || die "no RustDedicated in $SERVER_DIR"
  shim=$(vanilla_loopback_shim) && [ -f "$shim" ] || die "tools/loopback-bind.c did not build: the server would be public"
  (
    cd "$SERVER_DIR" || exit 1
    LD_PRELOAD="$shim${LD_PRELOAD:+:$LD_PRELOAD}" \
    LD_LIBRARY_PATH="$SERVER_DIR/RustDedicated_Data/Plugins:$SERVER_DIR/RustDedicated_Data/Plugins/x86_64${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
      exec ${VANILLA_WRAP:-} ./RustDedicated -batchmode -nographics -logfile "$log" \
      +server.ip 127.0.0.1 +rcon.ip 127.0.0.1 +app.listenip 127.0.0.1 "$@"</dev/null >/dev/null 2>&1
  ) &
  VANILLA_PID=$!
}

vanilla_running() { kill -0 "$VANILLA_PID" 2>/dev/null; }

vanilla_stop() {
  vanilla_running || return 0
  kill "$VANILLA_PID" 2>/dev/null
  i=0
  while vanilla_running && [ $i -lt 30 ]; do sleep 1; i=$((i + 1)); done
  kill -9 "$VANILLA_PID" 2>/dev/null
  wait "$VANILLA_PID" 2>/dev/null
}

# vanilla_wait SECONDS CMD... — polls CMD every 2 s until it succeeds, the server exits, or time runs out.
vanilla_wait() {
  deadline=$(($(date +%s) + $1)); shift
  while ! "$@"; do
    vanilla_running || return 1
    [ "$(date +%s)" -ge "$deadline" ] && return 1
    sleep 2
  done
}
