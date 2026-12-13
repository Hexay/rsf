"""What an overlay run changed against the artifact's own run (tools/fn-check.sh).

usage: report.py <base outcomes> <new outcomes> <base obs> <new obs> [--all]
Per fn: pass/fail/skip, with the artifact's counts where they differ. --all lists only the fns that moved.
Then each vector whose outcome changed, with the new reason, and a count of those that only observed something else.
exit: 0 no vector lost its pass, 1 some did
"""
import json, sys
from collections import Counter, defaultdict

LIST = 12
WHY = 400
# a wall-clock value in its save: two runs of one binary differ
UNSTABLE = ("BasePlayer.EndActiveConversation ",)


def outcomes(path):
    out = {}
    for line in open(path):
        r = json.loads(line)
        out[r["fn"], r["src"]] = (r["outcome"], r["why"])
    return out


def observations(path):
    return [l for l in open(path, errors="replace") if not l.startswith(UNSTABLE)]


def counts(c):
    s = f"{c['pass']} pass, {c['fail']} fail"
    if c["failu"]:
        s += f", {c['failu']} fail-unmodelled"
    return s + (f", {c['skip']} skip" if c["skip"] else "")


def main():
    args = [a for a in sys.argv[1:] if a != "--all"]
    base, new = outcomes(args[0]), outcomes(args[1])
    was, now = defaultdict(Counter), defaultdict(Counter)
    for k, (o, _) in base.items():
        was[k[0]][o] += 1
    for k, (o, _) in new.items():
        now[k[0]][o] += 1
    for f in sorted(now):
        moved = was[f] != now[f]
        if moved or "--all" not in sys.argv:
            print(f"{f}: {counts(now[f])}" + (f"   (artifact: {counts(was[f])})" if moved else ""))
    lost = [k for k in new if base.get(k, ("",))[0] == "pass" and new[k][0] != "pass"]
    won = [k for k in new if k in base and base[k][0] != "pass" and new[k][0] == "pass"]
    other = [k for k in new if k in base and base[k][0] != new[k][0] and k not in lost and k not in won]
    for title, ks in (("LOST", lost), ("other", other)):
        n = Counter(f for f, _ in ks)
        first = {f: (f, src) for f, src in reversed(ks)}
        for f in list(first)[::-1][:LIST]:
            o, why = new[first[f]]
            print(f"{title} {f} x{n[f]}, first [{first[f][1]}]: {base[first[f]][0]} -> {o}: {why[:WHY]}")
        if len(n) > LIST:
            print(f"{title}: {len(n) - LIST} more fns")
    if "--all" not in sys.argv:
        # why a fn that moved nothing still doesn't pass: the one being worked on
        stuck = {}
        for k, (o, why) in new.items():
            if o != "pass" and k not in lost and k not in other:
                stuck.setdefault((k[0], o), (k[1], why))
        for (f, o), (src, why) in list(stuck.items())[:LIST]:
            print(f"still {o} {f}, first [{src}]: {why[:WHY]}")
    a, b = observations(args[2]), observations(args[3])
    moved = sum(x != y for x, y in zip(a, b)) + abs(len(a) - len(b))
    total = sum(now.values(), Counter())
    print(f"== {counts(total)}; against the artifact: {len(lost)} lost, {len(won)} fixed, {len(other)} other; {moved} of {len(b)} observations differ")
    return 1 if lost else 0


sys.exit(main())
