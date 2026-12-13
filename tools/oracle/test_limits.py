"""python3 -I -m unittest discover -s tools/oracle: synth's per-fn limits."""

import json
import os
import sys
import tempfile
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
