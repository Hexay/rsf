"""git merge driver for data/regress/*.toml (docs/net/replay/MERGING.md § Merging).

usage: merge-regress.py <base %O> <ours %A> <theirs %B>   — writes the merge into <ours>, exit 0.

ours wins every field both sides have; a key only one side has is kept; `max_*` ceilings take the
lower value (an absent `max_state_diffs` = unchecked), except a side that raised one above the base
while adding an `accepted` reason keeps its raise; `accepted` and `absent` are unions, ours' order
first. The merged ceilings may be too tight for the merged code: `tools/merge-wave.sh`
re-measures and applies the branches' `Regress-Accept` trailers.
"""

import json
import re
import sys
import tomllib

UNION = ("accepted", "absent")


def load(path):
    with open(path, "rb") as f:
        data = f.read()
    return tomllib.loads(data.decode()) if data.strip() else {}


def accepts(side, base):
    """Whether `side` added an `accepted` reason since the merge base."""
    return bool(set(side.get("accepted", [])) - set(base.get("accepted", [])))


def ceiling(b, o, t, o_acc, t_acc):
    # A side that raised a ceiling above the base with a new accepted reason made a reviewed trade:
    # keep its raise. Otherwise the lower value.
    raised = [v for v, acc in ((o, o_acc), (t, t_acc)) if acc and isinstance(b, int) and v > b]
    return max(raised) if raised else min(o, t)


def merge(base, ours, theirs, acc=(False, False)):
    if "accepted" in ours or "accepted" in theirs:
        acc = (accepts(ours, base), accepts(theirs, base))
    out = dict(ours)
    for k, tv in theirs.items():
        if k not in out:
            out[k] = tv
            continue
        ov, bv = out[k], base.get(k)
        if isinstance(ov, dict) and isinstance(tv, dict):
            out[k] = merge(bv if isinstance(bv, dict) else {}, ov, tv, acc)
        elif k.startswith("max_") and isinstance(ov, int) and isinstance(tv, int):
            out[k] = ceiling(bv, ov, tv, *acc)
        elif k in UNION and isinstance(ov, list) and isinstance(tv, list):
            out[k] = ov + [x for x in tv if x not in ov]
    return out


def value(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, (int, float)):
        return repr(v)
    if isinstance(v, str):
        if '"' in v and "'" not in v and not re.search(r"[\x00-\x1f\x7f]", v):
            return f"'{v}'"
        return json.dumps(v, ensure_ascii=False)
    if isinstance(v, list):
        if len(v) < 2:
            return "[" + "".join(value(x) for x in v) + "]"
        return "[\n" + "".join(f"    {value(x)},\n" for x in v) + "]"
    raise TypeError(f"unsupported TOML value {v!r}")


def key(k):
    return k if re.fullmatch(r"[A-Za-z0-9_-]+", k) else json.dumps(k, ensure_ascii=False)


def dump(doc, prefix=""):
    plain = [(k, v) for k, v in doc.items() if not isinstance(v, dict)]
    tables = [(k, v) for k, v in doc.items() if isinstance(v, dict)]
    lines = [f"{key(k)} = {value(v)}" for k, v in plain]
    for k, v in tables:
        name = f"{prefix}{key(k)}"
        body = dump(v, name + ".")
        lines += ["", f"[{name}]"] + ([body] if body else [])
    return "\n".join(lines)


def main():
    base_path, ours_path, theirs_path = sys.argv[1:4]
    try:
        base, ours, theirs = load(base_path), load(ours_path), load(theirs_path)
        merged = merge(base, ours, theirs)
    except (tomllib.TOMLDecodeError, UnicodeDecodeError) as e:
        print(f"merge-regress: {e}; leaving a conflict", file=sys.stderr)
        return 1
    text = dump(merged).lstrip("\n") + "\n"
    with open(ours_path, "w", encoding="utf-8") as f:
        f.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
