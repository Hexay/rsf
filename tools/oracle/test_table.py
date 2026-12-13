"""python3 -I -m unittest discover -s tools/oracle: the batch's proof rule and fail parsing."""

import unittest

import table


def outcome(src, k, paired=0, why="", ret=None):
    return {"src": src, "outcome": k, "paired": paired, "why": why, "ret": ret}


def res(*outs):
    return {"sha": "abc", "summary": table.summarize(list(outs))}


VAN = {"seeds": 2, "trusted": 2, "inputs": 3, "key": "k"}


def row(side, result, van=VAN, calls=0, verdict="NotJudged"):
    return table.row("A.B", side, van, result, calls, {("A.B", side): verdict})


class Proof(unittest.TestCase):
    def test_zero_paired_is_skip_not_pass(self):
        r = row("hand", res(outcome("s~0", "pass"), outcome("s~1", "pass")))
        self.assertEqual(r["status"], "SKIP")

    def test_a_paired_pass_proves(self):
        r = row("hand", res(outcome("s~0", "pass", 2), outcome("s~1", "skip", why="not settable")))
        self.assertEqual((r["status"], r["paired"]), ("PASS", 2))

    def test_any_fail_fails_with_its_field(self):
        r = row("hand", res(outcome("s~0", "pass", 2), outcome("s~1", "fail", why="Foo#12.bar.x: vanilla 1 ours 2")), calls=5)
        self.assertEqual((r["status"], r["first_diff"], r["first_input"]), ("FAIL", "Foo.bar.x", "s~1"))

    def test_a_fail_with_an_unset_field_is_the_benchs(self):
        unset = outcome("s~0", "failu", why="pre Door.a: not settable; Door#1.b: vanilla kept 1 ours 2")
        r = row("hand", res(unset, outcome("s~1", "pass", 2)))
        self.assertEqual((r["status"], r["first_diff"]), ("BENCH", "Door.b"))
        self.assertNotIn("A.B", table.proven([r]))
        self.assertIn("| A.B | hand |", table.fails_md([r], "in").split("## Bench: field not set")[1])
        real = row("hand", res(unset, outcome("s~2", "fail", why="ret: vanilla 1 ours 2")))
        self.assertEqual(real["status"], "FAIL")

    def test_one_outcome_does_not_prove(self):
        outs = res(outcome("s~0", "pass", 1, ret=True), outcome("s~1", "pass", 1, ret=True))
        for verdict, status in (("One", "SKIP"), ("Two", "PASS"), ("OneValue", "PASS"), ("Constant", "PASS"), ("NotJudged", "PASS")):
            self.assertEqual(row("hand", outs, verdict=verdict)["status"], status, verdict)

    def test_one_value_still_needs_a_paired_pass(self):
        self.assertEqual(row("hand", res(outcome("s~0", "pass", ret=False)), verdict="OneValue")["status"], "SKIP")

    def test_only_passes_count_as_outcomes(self):
        outs = res(outcome("s~0", "pass", 1, ret=True), outcome("s~1", "skip", why="x", ret=False), outcome("s~2", "pass", 1, ret=True))
        self.assertEqual(outs["summary"]["rets"], [True])

    def test_false_and_zero_are_distinct_returns(self):
        outs = res(outcome("s~0", "pass", ret=False), outcome("s~1", "pass", ret=0), outcome("s~2", "pass"))
        self.assertEqual(len(outs["summary"]["rets"]), 2)

    def test_a_missing_verdict_is_an_error(self):
        with self.assertRaises(KeyError):
            table.row("A.B", "hand", VAN, res(outcome("s~0", "pass", 1)), 0, {})

    def test_vanilla_side_gaps_skip(self):
        self.assertEqual(row("hand", None, {"seeds": 1, "inputs": 0, "reasons": {"self-check: X": 1}})["reason"], "vanilla: self-check: X")
        self.assertEqual(row("hand", None, {"crashed": True})["status"], "SKIP")

    def test_emit_proves_only_where_no_hand_port_runs(self):
        hand_unported = row("hand", res(outcome("s~0", "skip", why="not ported")))
        emit = row("emit", res(outcome("s~0", "pass", 1)))
        self.assertIn("A.B", table.proven([hand_unported, emit]))
        hand_fail = row("hand", res(outcome("s~0", "fail", why="ret: vanilla 1 ours 2")))
        self.assertNotIn("A.B", table.proven([hand_fail, emit]))

    def test_first_diff_shapes(self):
        self.assertEqual(table.first_diff("ret: vanilla 1 ours 2"), "ret")
        self.assertEqual(table.first_diff("Foo.x: unset; Bar#3.y: vanilla 1 ours 2"), "Bar.y")
        self.assertEqual(table.first_diff("static Foo.s: vanilla 1 ours 2"), "static Foo.s")


if __name__ == "__main__":
    unittest.main()
