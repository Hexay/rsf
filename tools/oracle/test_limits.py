"""python3 -I -m unittest discover -s tools/oracle: synth's per-fn limits."""

import json
import os
import subprocess
import sys
import tempfile
import time
import unittest

import limits
import table

# a stand-in for synth: marks a fn, then allocates or sleeps
FAKE = """
import sys, time
open(sys.argv[1] + "/vanilla/A.B.started", "w").write("k1")
if sys.argv[2] == "mem":
    x = []
    while True:
        x.append(bytearray(8 << 20)); time.sleep(0.01)
time.sleep(60)
"""

PID_THEN_SLEEP = """
import os, sys
open(sys.argv[1] + ".tmp", "w").write(str(os.getpid()))
os.rename(sys.argv[1] + ".tmp", sys.argv[1])
os.execlp("sleep", "sleep", "60")
"""


def running(pid):
    """Whether `pid` is the stand-in's `sleep`, not yet killed."""
    try:
        with open(f"/proc/{pid}/stat") as f:
            return f.read().split()[1:3] in (["(sleep)", "S"], ["(sleep)", "R"])
    except OSError:
        return False


def within(secs, cond):
    end = time.monotonic() + secs
    while not cond():
        if time.monotonic() > end:
            return False
        time.sleep(0.05)
    return True


class Limits(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.inputs = self.dir.name
        for d in ("vanilla", "vectors"):
            os.mkdir(f"{self.inputs}/{d}")
        with open(f"{self.inputs}/vectors/A.B.jsonl", "w") as f:
            f.write("{}\n")
        self.saved = limits.over.__defaults__

    def tearDown(self):
        limits.over.__defaults__ = self.saved
        self.dir.cleanup()

    def stop(self, how, mem_mb, fn_secs):
        limits.over.__defaults__ = (mem_mb, fn_secs)
        with open(os.devnull, "w") as null:
            rc, fn, why = limits.run([sys.executable, "-I", "-c", FAKE, self.inputs, how], self.inputs, null, os.environ.copy(), self.inputs)
        self.assertEqual((rc, fn), (-9, "A.B"))
        with open(f"{self.inputs}/vanilla/A.B.json") as f:
            rec = json.load(f)
        self.assertEqual(rec, {"key": "k1", "hung": why})
        self.assertEqual(os.listdir(f"{self.inputs}/vectors"), [])
        self.assertIsNone(limits.marker(self.inputs))
        row = table.row("A.B", "hand", rec, None, 0, {})
        self.assertEqual((row["status"], why in row["reason"]), ("SKIP", True))
        return why

    def test_memory(self):
        self.assertIn("memory", self.stop("mem", 200, 60))

    def test_time(self):
        self.assertEqual(self.stop("sleep", 4096, 1), "over 1 s")

    def test_marker_removed_while_listing(self):
        kept = f"{self.inputs}/vanilla/C.D.started"
        with open(kept, "w") as f:
            f.write("k1")
        real, limits.glob.glob = limits.glob.glob, lambda _: [f"{self.inputs}/vanilla/gone.started", kept]
        try:
            self.assertEqual(limits.marker(self.inputs), kept)
        finally:
            limits.glob.glob = real

    def test_synth_dies_with_its_wrapper(self):
        pid_file = f"{self.inputs}/pid"
        synth = [sys.executable, "-I", "-c", PID_THEN_SLEEP, pid_file]
        wrapper = subprocess.Popen([sys.executable, "-I", limits.__file__, self.inputs, f"{self.inputs}/res", *synth])
        try:
            self.assertTrue(within(10, lambda: os.path.exists(pid_file)))
            with open(pid_file) as f:
                pid = int(f.read())
            self.assertTrue(within(5, lambda: running(pid)))
        finally:
            wrapper.kill()
            wrapper.wait()
        self.assertTrue(within(5, lambda: not running(pid)))

    def lock(self, body):
        """`limits.locked` of a command that exits 5, with a stand-in locked.sh."""
        fake = f"{self.inputs}/locked.sh"
        with open(fake, "w") as f:
            f.write(f"#!/bin/sh\n{body}\n")
        os.chmod(fake, 0o755)
        real, limits.LOCKED = limits.LOCKED, fake
        try:
            with open(os.devnull, "w") as null:
                return limits.locked(["sh", "-c", "exit 5"], self.inputs, null, os.environ.copy(), self.inputs)
        finally:
            limits.LOCKED = real

    def test_locked(self):
        self.assertEqual(self.lock('[ "$1" = synth ] || exit 2; shift; exec "$@"'), (5, None, None))

    def test_refused(self):
        with self.assertRaises(SystemExit) as e:
            self.lock("exit 79")
        self.assertIn("rc=79", str(e.exception))


if __name__ == "__main__":
    unittest.main()
