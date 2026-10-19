"""Triggers a RenderDoc frame capture of an already-injected RustClient.exe on each director
`capture` signal (docs/client/FIDELITY.md § RenderDoc). UNTESTED here: RenderDoc was not installed
when this was written; the calls follow RenderDoc 1.3x's documented Python API.

Run inside RenderDoc's Python (its `renderdoc` module must match the RenderDoc build):
    qrenderdoc --python tools/fidelity/rdc/trigger.py
Environment: RDC_SIGNALS (signal JSONL, default out/fidelity/signal.jsonl),
             RDC_OUT (where captures are copied, default out/fidelity/rdc).
"""

import json
import os
import time

import renderdoc as rd

SIGNALS = os.environ.get("RDC_SIGNALS", "out/fidelity/signal.jsonl")
OUT = os.environ.get("RDC_OUT", "out/fidelity/rdc")


def connect():
    """The first target RenderDoc injected on this machine (the client launched under it)."""
    ident = rd.EnumerateRemoteTargets("localhost", 0)
    if ident == 0:
        raise SystemExit("no RenderDoc target: launch RustClient.exe from RenderDoc first")
    tc = rd.CreateTargetControl("localhost", ident, "rsf-fidelity", True)
    if tc is None:
        raise SystemExit("could not connect to the RenderDoc target")
    print("connected to", tc.GetTarget(), "pid", tc.GetPID())
    return tc


def tail(path, offset):
    if not os.path.exists(path):
        return [], offset
    size = os.path.getsize(path)
    if size < offset:
        offset = 0
    with open(path, "r", encoding="utf-8") as f:
        f.seek(offset)
        text = f.read()
    lines = text.split("\n")
    complete, rest = lines[:-1], lines[-1]
    return [json.loads(l) for l in complete if l.strip()], offset + len(text) - len(rest)


def main():
    os.makedirs(OUT, exist_ok=True)
    tc = connect()
    offset = os.path.getsize(SIGNALS) if os.path.exists(SIGNALS) else 0
    pending = []
    while True:
        signals, offset = tail(SIGNALS, offset)
        for s in signals:
            if s["event"] == "capture":
                print("capture", s["scene"])
                tc.TriggerCapture(1)
                pending.append(s["scene"])
            elif s["event"] == "done":
                print("director done")
        msg = tc.ReceiveMessage(None)
        if msg.type == rd.TargetControlMessageType.NewCapture and pending:
            scene = pending.pop(0)
            dest = os.path.join(OUT, scene + ".rdc")
            tc.CopyCapture(msg.newCapture.captureId, os.path.abspath(dest))
            print(scene, "->", dest)
        elif msg.type == rd.TargetControlMessageType.Disconnected:
            raise SystemExit("target disconnected")
        time.sleep(0.05)


main()
