"""python3 -I -m unittest discover -s tools/oracle: the batch's statuses and fail parsing. The proof rule itself is
rsf_vectors::evidence::proof's."""

import unittest

import table


def outcome(src, k, paired=0, why="", ret=None):
    return {"src": src, "outcome": k, "paired": paired, "why": why, "ret": ret}


def res(*outs, unlikely=None):
    """`unlikely`: src → its changed fields; every other input is recorded."""
    tiers = {o["src"]: {"origin": "recorded", "differs": 0} for o in outs}
    tiers.update({s: {"origin": "unlikely", "differs": n} for s, n in (unlikely or {}).items()})
    return {"sha": "abc", "summary": table.summarize(list(outs), tiers)}


VAN = {"seeds": 2, "trusted": 2, "inputs": 3, "key": "k"}


def row(side, result, van=VAN, calls=0, verdict="Proven", second=""):
    return table.row("A.B", side, van, result, calls, {("A.B", side): (verdict, second)})


class Proof(unittest.TestCase):
    def test_the_verdict_decides_without_a_fail(self):
        outs = res(outcome("s~0", "pass", 2), outcome("s~1", "skip", why="not settable"))
        r = row("hand", outs)
        self.assertEqual((r["status"], r["paired"], r["second"]), ("PASS", 2, ""))
        self.assertEqual(row("hand", outs, second="Edge")["second"], "Edge")
        for verdict in ("Unpaired", "OnlyUnlikely", "OneReturn"):
            self.assertEqual(row("hand", outs, verdict=verdict)["status"], "SKIP", verdict)

    def test_any_fail_fails_with_its_field(self):
        r = row("hand", res(outcome("s~0", "pass", 2), outcome("s~1", "fail", why="Foo#12.bar.x: vanilla 1 ours 2")), calls=5)
        self.assertEqual((r["status"], r["first_diff"], r["first_input"]), ("FAIL", "Foo.bar.x", "s~1"))

    def test_a_fail_on_an_unlikely_state_is_listed_not_failed(self):
        outs = [outcome("s~0", "pass", 2)] + [outcome(f"s~{i}", "fail", why="ret: vanilla 1 ours 2") for i in (1, 2)]
        r = row("hand", res(*outs, unlikely={"s~1": 4, "s~2": 1}))
        self.assertEqual((r["status"], r["fail"], [u[:2] for u in r["unlikely"]]), ("PASS", 0, [[1, "s~2"], [4, "s~1"]]))
        listed = table.fails_md([r], "in").split("## Differs on an unlikely state")[1]
        self.assertIn("| 1 | A.B | hand | 0 | 2 | `s~2` |", listed)

    def test_a_fail_with_an_unset_field_is_the_benchs(self):
        unset = outcome("s~0", "failu", why="pre Door.a: not settable; Door#1.b: vanilla kept 1 ours 2")
        r = row("hand", res(unset, outcome("s~1", "pass", 2)))
        self.assertEqual((r["status"], r["first_diff"]), ("BENCH", "Door.b"))
        self.assertNotIn("A.B", table.proven([r]))
        self.assertIn("| A.B | hand |", table.fails_md([r], "in").split("## Bench: field not set")[1])
        real = row("hand", res(unset, outcome("s~2", "fail", why="ret: vanilla 1 ours 2")))
        self.assertEqual(real["status"], "FAIL")

    def test_only_distinct_passes_go_to_the_verdict(self):
        outs = res(outcome("s~0", "pass", 1, ret=True), outcome("s~1", "skip", why="x", ret=False), outcome("s~2", "pass", 3, ret=True),
                   outcome("s~3", "pass", ret=0), outcome("s~4", "pass", ret=False))
        self.assertEqual(sorted(str(p["ret"]) for p in outs["summary"]["passes"]), ["0", "False", "True"])

    def test_an_input_without_a_tier_is_an_error(self):
        with self.assertRaises(KeyError):
            table.summarize([outcome("s~0", "pass", 1)], {})

    def test_a_missing_verdict_is_an_error(self):
        with self.assertRaises(KeyError):
            table.row("A.B", "hand", VAN, res(outcome("s~0", "pass", 1)), 0, {})

    def test_vanilla_side_gaps_skip(self):
        self.assertEqual(row("hand", None, {"seeds": 1, "inputs": 0, "reasons": {"self-check: X": 1}})["reason"], "vanilla: self-check: X")
        self.assertEqual(row("hand", None, {"crashed": True})["status"], "SKIP")

    def test_emit_proves_only_where_no_hand_port_runs(self):
        hand_unported = row("hand", res(outcome("s~0", "skip", why="not ported")), verdict="Unpaired")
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
