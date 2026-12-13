"""shader-oracle sweep summaries -> gate rows (stdout), or the unmatched materials (--rows, for the queue).

usage: sweep.py <sweep dir> [--rows] [--check <name>] [--total]
A material matches when every G-buffer term's p99 abs error is within one 8-bit step.
--check names the gate check the rows belong to (default sweep; xlate-sweep output: xlate).
--total: one set of rows over every summary (ran, matching, shaders_matching, not_run), not one per family.
"""
import pathlib
import sys

STEP = 4.0e-3


def materials(summary):
    """(family, [(material, {term: p99})], not-run count) of one summary.md."""
    lines = summary.read_text(encoding="utf-8").splitlines()
    family = lines[0].lstrip("# ").rsplit(":", 1)[0]
    terms, rows = [], []
    for line in lines:
        cells = [c.strip() for c in line.strip("|").split("|")]
        if line.startswith("| material"):
            terms = cells[2:]
        elif line.startswith("|") and terms and len(cells) == len(terms) + 2 and "/" in cells[2]:
            rows.append((cells[0], {t: float(c.split("/")[1]) for t, c in zip(terms, cells[2:])}))
    not_run = sum(1 for line in lines if line.startswith("- "))
    return family, rows, not_run


def main():
    sys.stdout.reconfigure(newline="\n")
    root = pathlib.Path(sys.argv[1])
    check = sys.argv[sys.argv.index("--check") + 1] if "--check" in sys.argv else "sweep"
    total = {"ran": 0, "matching": 0, "not_run": 0, "shaders_matching": 0}
    for summary in sorted(root.glob("*/summary.md")):
        family, rows, not_run = materials(summary)
        bad = [(name, {t: v for t, v in p99.items() if v > STEP}) for name, p99 in rows]
        if "--total" in sys.argv:
            matching = sum(1 for _, over in bad if not over)
            total["ran"] += len(rows)
            total["matching"] += matching
            total["not_run"] += not_run
            total["shaders_matching"] += bool(rows) and matching == len(rows) and not not_run
            continue
        if "--rows" in sys.argv:
            for name, over in bad:
                if over:
                    worst = max(over, key=over.get)
                    print(f"{family}\t{name}\t{len(over)} terms over {STEP:g}, worst {worst} p99 {over[worst]:.1e}")
            continue
        cells = sum(len(p99) for _, p99 in rows)
        print(f"{check}\t{family}.ran\tfloor\t{len(rows)}")
        print(f"{check}\t{family}.matching\tfloor\t{sum(1 for _, over in bad if not over)}")
        print(f"{check}\t{family}.terms_ok\tfloor\t{cells - sum(len(over) for _, over in bad)}")
        print(f"{check}\t{family}.not_run\tceiling\t{not_run}")
    if "--total" in sys.argv:
        for key, value in total.items():
            print(f"{check}\t{key}\t{'ceiling' if key == 'not_run' else 'floor'}\t{value}")


if __name__ == "__main__":
    main()
