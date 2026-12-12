"""python3 -I -m unittest discover -s tools/oracle: the batch's proof rule and fail parsing."""

import unittest

import table


def outcome(src, k, paired=0, why=""):
    return {"src": src, "outcome": k, "paired": paired, "why": why}


def res(*outs):
    return {"sha": "abc", "summary": table.summarize(list(outs))}


VAN = {"seeds": 2, "trusted": 2, "inputs": 3, "key": "k"}


class Proof(unittest.TestCase):
    def test_zero_paired_is_skip_not_pass(self):
        r = table.row("A.B", "hand", VAN, res(outcome("s~0", "pass"), outcome("s~1", "pass")), 0)
        self.assertEqual(r["status"], "SKIP")

    def test_a_paired_pass_proves(self):
        r = table.row("A.B", "hand", VAN, res(outcome("s~0", "pass", 2), outcome("s~1", "skip", why="not settable")), 5)
        self.assertEqual((r["status"], r["paired"]), ("PASS", 2))

    def test_any_fail_fails_with_its_field(self):
        r = table.row("A.B", "hand", VAN, res(outcome("s~0", "pass", 2), outcome("s~1", "fail", why="Foo#12.bar.x: vanilla 1 ours 2")), 5)
        self.assertEqual((r["status"], r["first_diff"], r["first_input"]), ("FAIL", "Foo.bar.x", "s~1"))

    def test_vanilla_side_gaps_skip(self):
        self.assertEqual(table.row("A.B", "hand", {"seeds": 1, "inputs": 0, "reasons": {"self-check: X": 1}}, None, 0)["reason"], "vanilla: self-check: X")
        self.assertEqual(table.row("A.B", "hand", {"crashed": True}, None, 0)["status"], "SKIP")

    def test_emit_proves_only_where_no_hand_port_runs(self):
        hand_unported = table.row("A.B", "hand", VAN, res(outcome("s~0", "skip", why="not ported")), 0)
        emit = table.row("A.B", "emit", VAN, res(outcome("s~0", "pass", 1)), 0)
        self.assertIn("A.B", table.proven([hand_unported, emit]))
        hand_fail = table.row("A.B", "hand", VAN, res(outcome("s~0", "fail", why="ret: vanilla 1 ours 2")), 0)
        self.assertNotIn("A.B", table.proven([hand_fail, emit]))

    def test_first_diff_shapes(self):
        self.assertEqual(table.first_diff("ret: vanilla 1 ours 2"), "ret")
        self.assertEqual(table.first_diff("Foo.x: unset; Bar#3.y: vanilla 1 ours 2"), "Bar.y")
        self.assertEqual(table.first_diff("static Foo.s: vanilla 1 ours 2"), "static Foo.s")


if __name__ == "__main__":
    unittest.main()
