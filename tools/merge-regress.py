"""git merge driver for data/regress/*.toml (docs/net/REPLAY.md § Merging).

usage: merge-regress.py <base %O> <ours %A> <theirs %B>   — writes the merge into <ours>, exit 0.

ours wins every field both sides have; a key only one side has is kept; `max_*` ceilings take the
lower value (an absent `max_state_diffs` = unchecked); `accepted` and `absent` are unions, ours'
order first. The merged ceilings may be too tight for the merged code: `tools/merge-wave.sh`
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


def merge(ours, theirs):
    out = dict(ours)
    for k, tv in theirs.items():
        if k not in out:
            out[k] = tv
            continue
        ov = out[k]
        if isinstance(ov, dict) and isinstance(tv, dict):
            out[k] = merge(ov, tv)
        elif k.startswith("max_") and isinstance(ov, int) and isinstance(tv, int):
            out[k] = min(ov, tv)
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
    _base, ours_path, theirs_path = sys.argv[1:4]
    try:
        merged = merge(load(ours_path), load(theirs_path))
    except (tomllib.TOMLDecodeError, UnicodeDecodeError) as e:
        print(f"merge-regress: {e}; leaving a conflict", file=sys.stderr)
        return 1
    text = dump(merged).lstrip("\n") + "\n"
    with open(ours_path, "w", encoding="utf-8") as f:
        f.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
