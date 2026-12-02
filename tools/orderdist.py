"""In-frame order of ordered `Entities` sends, ours vs vanilla (snapcount.py counts them; this orders them).

Per vanilla (connection, send frame `sf`), every pair of (entity, k-th ordered send to that connection)
that both sides sent is discordant when ours sent the two in the other order. `same` counts only
pairs ours also sent in one frame. Needs a tap with `sf` (captures after 2026-11-20); others score 0 pairs.

usage:
  orderdist.py <entry dir> <run dir>...          pairs / discordant per run
  orderdist.py --ab <ab-bytes out dir> [N]       every entry of an ab-bytes --keep-runs dir: A vs B totals,
                                                 better/worse counts, the N worst entries (default 10)

<entry dir> is out/regress/<entry> (tap.jsonl); a run dir holds report.json, ours.jsonl and idmap.json.
Run from the checkout root. Lower is better; judge a change by B − A, not by zero.
"""
import json
import os
import sys
from collections import defaultdict

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import snapcount  # noqa: E402


def vanilla_frames(entry, rep):
    """(conn, sf) → [(uid, k)] of vanilla's ordered sends inside the window, in send order."""
    w = rep["window"]
    conns = {c["conn"] for c in rep["connections"]}
    k = defaultdict(int)
    frames = defaultdict(list)
    with open(f"{entry}/tap.jsonl") as f:
        for line in f:
            if '"Entities"' not in line:
                continue
            r = json.loads(line)
            if r.get("dir") != "out" or r["conn"] not in conns or "sf" not in r:
                continue
            if not (w["origin"] <= r["t"] <= w["end"]):
                continue
            num, uid = snapcount.uid_of(r["raw"])
            if num == snapcount.UNORDERED:
                continue
            k[(r["conn"], uid)] += 1
            frames[(r["conn"], r["sf"])].append((uid, k[(r["conn"], uid)]))
    return frames


def ours_positions(entry, run):
    """(conn, vanilla uid, k) → (send index, aligned t) of ours' ordered sends."""
    _, rows = snapcount.load(entry, run)
    k = defaultdict(int)
    pos = {}
    for i, (t, c, u, unordered) in enumerate(rows):
        if unordered:
            continue
        k[(c, u)] += 1
        pos[(c, u, k[(c, u)])] = (i, round(t, 6))
    return pos


def score(entry, run):
    """(pairs, discordant, same-frame pairs, same-frame discordant)."""
    rep = json.load(open(f"{run}/report.json"))
    frames = vanilla_frames(entry, rep)
    pos = ours_positions(entry, run)
    pairs = disc = same = same_disc = 0
    for (c, _), keys in frames.items():
        got = [pos.get((c, u, k)) for u, k in keys]
        for i, a in enumerate(got):
            if a is None:
                continue
            for b in got[i + 1:]:
                if b is None:
                    continue
                d = a[0] > b[0]
                pairs += 1
                disc += d
                if a[1] == b[1]:
                    same += 1
                    same_disc += d
    return pairs, disc, same, same_disc


def ab(out, shown):
    rows = []
    for e in sorted(os.listdir(f"{out}/a")):
        if not os.path.isdir(f"{out}/b/{e}"):
            continue
        a, b = score(f"out/regress/{e}", f"{out}/a/{e}"), score(f"out/regress/{e}", f"{out}/b/{e}")
        if a[0]:
            rows.append((e, a[1], b[1]))
    better = sum(b < a for _, a, b in rows)
    worse = sorted((r for r in rows if r[2] > r[1]), key=lambda r: r[1] - r[2])
    print(f"{len(rows)} entries with sf pairs: {better} better, {len(worse)} worse; "
          f"discordant {sum(r[1] for r in rows)} -> {sum(r[2] for r in rows)}")
    for e, a, b in worse[:shown]:
        print(f"  worse {e}: {a} -> {b}")


def main():
    a = sys.argv[1:]
    if not a:
        sys.exit(__doc__)
    if a[0] == "--ab":
        return ab(a[1], int(a[2]) if len(a) > 2 else 10)
    for run in a[1:]:
        p, d, s, sd = score(a[0], run)
        print(f"{run}: pairs {p} discordant {d}; same-frame pairs {s} discordant {sd}")


if __name__ == "__main__":
    main()
