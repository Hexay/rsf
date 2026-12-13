"""Per-fn time and memory limits on `mono-oracle synth` (docs/oracle/BATCH.md § Incremental). synth marks the fn it
is on with `inputs/vanilla/<fn>.started` (its key); over a limit the run is killed and that fn recorded `hung`."""

import glob
import json
import os
import subprocess
import time

import table

# ordinary fns peak at 1.8 GB, the slowest took 90 s; BasePlayer.EnsureDismounted grew 1.9 GB/s (2026-12-13)
FN_SECS = 300
MEM_MB = 4096
POLL_S = 0.25
# backstop for growth between two polls
SCOPE = ["systemd-run", "--user", "--scope", "-q", "-p", "MemoryMax=6G", "-p", "MemorySwapMax=0"]


def rss_mb(pid):
    try:
        with open(f"/proc/{pid}/status") as f:
            return next((int(l.split()[1]) // 1024 for l in f if l.startswith("VmRSS")), 0)
    except OSError:
        return 0


def over(rss, on_fn_secs, mem_mb=MEM_MB, fn_secs=FN_SECS):
    """Why the run must stop, or None."""
    if rss > mem_mb:
        return f"memory over {mem_mb} MB"
    if on_fn_secs > fn_secs:
        return f"over {fn_secs} s"
    return None


def marker(inputs):
    """The `.started` marker of the fn synth is on, or None."""
    found = glob.glob(f"{inputs}/vanilla/*.started")
    return max(found, key=os.path.getmtime) if found else None


def record_hung(inputs, why):
    """Records the marked fn as hung under its key, so a rerun skips it until its inputs or the oracle change.
    Returns the fn, or None when nothing was marked."""
    m = marker(inputs)
    if m is None:
        return None
    fn = os.path.basename(m)[: -len(".started")]
    with open(m) as f:
        key = f.read().strip()
    table.write_atomic(f"{inputs}/vanilla/{fn}.json", json.dumps({"key": key, "hung": why}))
    stale = f"{inputs}/vectors/{fn}.jsonl"
    if os.path.exists(stale):
        os.remove(stale)
    os.remove(m)
    return fn


def run(cmd, inputs, out, env, cwd):
    """Runs synth under the limits. Returns (rc, fn recorded hung or None, why)."""
    p = subprocess.Popen(SCOPE + cmd, cwd=cwd, env=env, stdout=out, stderr=subprocess.STDOUT)
    on, since = None, time.monotonic()
    while p.poll() is None:
        time.sleep(POLL_S)
        m = marker(inputs)
        if m != on:
            on, since = m, time.monotonic()
        # --scope execs the command, so p.pid is synth itself
        why = over(rss_mb(p.pid), time.monotonic() - since if on else 0)
        if why:
            p.kill()
            p.wait()
            return p.returncode, record_hung(inputs, why), why
    return p.returncode, None, None
