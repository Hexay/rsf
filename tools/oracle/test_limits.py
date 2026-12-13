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


if __name__ == "__main__":
    unittest.main()
