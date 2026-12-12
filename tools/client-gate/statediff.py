"""statediff report.json files -> gate rows (stdout).

usage: statediff.py <dir holding <run>/<layer>/<scene>/report.json>
Per scene: matched names (floor); open value, keyword and vanilla-only findings (ceilings).
"""
import collections
import json
import pathlib
import sys

CEILINGS = ("value", "keywords", "only_a")


def main():
    sys.stdout.reconfigure(newline="\n")
    root = pathlib.Path(sys.argv[1])
    for report in sorted(root.glob("*/*/*/report.json")):
        run, layer, scene = report.parts[-4:-1]
        data = json.loads(report.read_text(encoding="utf-8"))
        open_by_kind = collections.Counter(f["kind"] for f in data["findings"] if "allowed" not in f)
        key = f"{run}.{layer}.{scene}"
        print(f"statediff\t{key}.matched\tfloor\t{sum(data['matched'].values())}")
        for kind in CEILINGS:
            print(f"statediff\t{key}.{kind}\tceiling\t{open_by_kind[kind]}")


if __name__ == "__main__":
    main()
