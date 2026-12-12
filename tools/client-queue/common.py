"""Shared by the per-lane queue generators (docs/client/CLIENT-AGENT-BRIEF.md § Queue)."""
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
GATE = ROOT / "out/client/gate"
sys.stdout.reconfigure(newline="\n")


def row(lane, item, evidence, next_command):
    """One queue.tsv row: lane letter (fleet-plan § 3.2), item, evidence, the command to start from."""
    cells = (lane, item, evidence, next_command)
    sys.stdout.write("\t".join(str(c).replace("\t", " ") for c in cells) + "\n")


def todo(lane, item, missing):
    row(lane, item, f"TODO: {missing}", "-")
