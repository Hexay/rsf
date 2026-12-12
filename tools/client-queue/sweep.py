"""Lane A: materials of the gate's shader-oracle sweep whose G-buffer terms miss vanilla's."""
import subprocess
import sys

from common import GATE, ROOT, row, todo


def main():
    if not list((GATE / "sweep").glob("*/summary.md")):
        todo("A", "shader-oracle mismatches", "no out/client/gate/sweep: task client:gate -- --only sweep")
        return
    parser = ROOT / "tools/client-gate/sweep.py"
    listing = subprocess.run([sys.executable, str(parser), str(GATE / "sweep"), "--rows"], capture_output=True, text=True, check=True)
    for line in listing.stdout.splitlines():
        family, material, evidence = line.split("\t")
        row("A", f"{family}: {material}", evidence, f'shader-oracle run --material "{material}"')


if __name__ == "__main__":
    main()
