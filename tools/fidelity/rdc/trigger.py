"""Triggers a RenderDoc frame capture of a program already running under RenderDoc on each
`capture` signal of a fidelity signal file (docs/client/FIDELITY.md § RenderDoc), copies each
capture to RDC_OUT/<scene>.rdc and exits once the run's `done` arrives and every capture is in.

    fidelity rdc trigger --signals <signal.jsonl> --out <dir>
(which runs `qrenderdoc --python tools/fidelity/rdc/trigger.py`).

Environment: RDC_SIGNALS (default out/fidelity/signal.jsonl), RDC_OUT (default out/fidelity/rdc),
RDC_TIMEOUT_S (give up after this long without a signal or capture, default 900),
RDC_CONNECT_S (wait this long for the program to appear under RenderDoc, default 60), RDC_TOOLS (this directory). Log: RDC_OUT/trigger.log.
"""

import json
import os
import shutil
import sys
import time

sys.dont_write_bytecode = True  # no __pycache__ in the repo
sys.path.insert(0, os.environ.get("RDC_TOOLS", "tools/fidelity/rdc"))

import renderdoc as rd  # noqa: E402
import rdcutil as u  # noqa: E402

SIGNALS = os.environ.get("RDC_SIGNALS", "out/fidelity/signal.jsonl")
OUT = os.environ.get("RDC_OUT", "out/fidelity/rdc")
TIMEOUT = float(os.environ.get("RDC_TIMEOUT_S", "900"))
CONNECT_S = float(os.environ.get("RDC_CONNECT_S", "60"))


def connect():
    """The first RenderDoc target on this machine: the program launched under RenderDoc. Forced:
    the RenderDoc UI that launched it loses its connection (the program keeps running)."""
    deadline = time.time() + CONNECT_S
    while time.time() < deadline:
        ident = rd.EnumerateRemoteTargets("localhost", 0)
        if ident:
            tc = rd.CreateTargetControl("localhost", ident, "rsf-fidelity", True)
            if tc is not None and tc.Connected():
                u.log("connected to", tc.GetTarget(), "pid", tc.GetPID(), "ident", ident)
                return tc
        time.sleep(0.5)
    raise SystemExit("no RenderDoc target: start the program under RenderDoc first")


class Tail:
    """New complete JSON lines of a file, from its end at creation; restarts on truncation."""

    def __init__(self, path):
        self.path = path
        self.offset = os.path.getsize(path) if os.path.exists(path) else 0

    def poll(self):
        if not os.path.exists(self.path):
            return []
        if os.path.getsize(self.path) < self.offset:
            self.offset = 0
        with open(self.path, "rb") as f:
            f.seek(self.offset)
            data = f.read()
        end = data.rfind(b"\n") + 1
        self.offset += end
        out = []
        for line in data[:end].decode("utf-8", "replace").splitlines():
            try:
                out.append(json.loads(line))
            except ValueError:
                pass
        return out


def copy(tc, cap, dest):
    """A local target's capture is already a file; a remote one streams over the connection."""
    if cap.local and os.path.exists(cap.path):
        shutil.copyfile(cap.path, dest)
        return
    tc.CopyCapture(cap.captureId, dest)
    while tc.ReceiveMessage(None).type != rd.TargetControlMessageType.CaptureCopied:
        pass


def main():
    os.makedirs(OUT, exist_ok=True)
    tc = connect()
    tail = Tail(SIGNALS)
    pending, copied, done = [], 0, False
    last = time.time()
    while not (done and not pending):
        for s in tail.poll():
            last = time.time()
            if s.get("event") == "capture":
                u.log("capture", s.get("scene"))
                tc.TriggerCapture(1)
                pending.append(s.get("scene") or "frame")
            elif s.get("event") == "done":
                u.log("director done;", len(pending), "captures pending")
                done = True
        msg = tc.ReceiveMessage(None)
        if msg.type == rd.TargetControlMessageType.NewCapture:
            last = time.time()
            scene = pending.pop(0) if pending else "extra-%d" % msg.newCapture.captureId
            dest = os.path.abspath(os.path.join(OUT, scene + ".rdc"))
            copy(tc, msg.newCapture, dest)
            copied += 1
            u.log(scene, "->", dest)
        elif msg.type == rd.TargetControlMessageType.Disconnected:
            u.log("target disconnected;", len(pending), "captures lost")
            return 1 if pending or not copied else 0
        if time.time() - last > TIMEOUT:
            u.log("timed out")
            return 1
        time.sleep(0.02)
    tc.Shutdown()
    u.log("copied", copied, "captures")
    return 0


u.run_main(main, os.path.join(OUT, "trigger.log"))
