"""Judges a client gate run: measured.tsv against data/client-gate/<check>.toml.

usage: ratchet.py <measured.tsv> <ratchet dir> [--update]
measured.tsv rows: check, key, floor|ceiling|skip|note, value (skip and note: key "-", value = the text).
Rules: docs/client/CLIENT-AGENT-BRIEF.md § Gate.
"""
import collections
import pathlib
import sys
import tomllib

BETTER = {"floor": lambda new, old: new > old, "ceiling": lambda new, old: new < old}
HEADER = "# task client:gate ratchet: [floor] may not drop, [ceiling] may not rise. Written by --update only.\n"
SHOWN = 6


def number(text):
    value = float(text)
    return int(value) if value.is_integer() else value


def read_measured(path):
    checks = collections.OrderedDict()
    for line in path.read_text(encoding="utf-8").splitlines():
        check, key, kind, value = line.split("\t")
        entry = checks.setdefault(check, {"skip": None, "note": None, "floor": {}, "ceiling": {}})
        if kind in ("skip", "note"):
            entry[kind] = value
        else:
            entry[kind][key] = number(value)
    return checks


def read_ratchet(path):
    if not path.exists():
        return None
    data = tomllib.loads(path.read_text(encoding="utf-8"))
    return {kind: data.get(kind, {}) for kind in BETTER}


def write_ratchet(path, ratchet):
    lines = [HEADER]
    for kind in BETTER:
        lines.append(f"[{kind}]\n")
        lines += [f'"{key}" = {value}\n' for key, value in sorted(ratchet[kind].items())]
        lines.append("\n")
    path.write_text("".join(lines).rstrip("\n") + "\n", encoding="utf-8", newline="\n")


def judge(measured, ratchet):
    """(regressions, improved keys, new keys, tightened ratchet)."""
    regressions, improved, new = [], [], []
    tight = {kind: dict(ratchet[kind]) for kind in BETTER}
    for kind, better in BETTER.items():
        for key, old in ratchet[kind].items():
            if key not in measured[kind]:
                regressions.append(f"{key}: not measured ({kind} {old})")
        for key, value in measured[kind].items():
            old = ratchet[kind].get(key)
            if old is None:
                new.append(key)
                tight[kind][key] = value
            elif better(value, old):
                improved.append(f"{key} {old} -> {value}")
                tight[kind][key] = value
            elif value != old:
                regressions.append(f"{key}: {value}, {kind} {old}")
    return regressions, improved, new, tight


def main():
    measured_path, ratchet_dir = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    update = "--update" in sys.argv
    failed = False
    for check, measured in read_measured(measured_path).items():
        if measured["skip"]:
            print(f"SKIP  {check:<10} !!! {measured['skip']} !!!")
            continue
        path = ratchet_dir / f"{check}.toml"
        ratchet = read_ratchet(path) or {kind: {} for kind in BETTER}
        regressions, improved, new, tight = judge(measured, ratchet)
        keys = sum(len(measured[kind]) for kind in BETTER)
        notes = [f"{keys} values"]
        if improved:
            notes.append(f"{len(improved)} improved")
        if new:
            notes.append(f"{len(new)} unratcheted")
        if (improved or new) and not update:
            notes.append("gate --update tightens")
        print(f"{'FAIL' if regressions else 'PASS'}  {check:<10} {', '.join(notes)}")
        if measured["note"]:
            print(f"        !!! {measured['note']} !!!")
        for line in regressions[:SHOWN] + improved[:SHOWN]:
            print(f"        {line}")
        hidden = max(len(regressions) - SHOWN, 0) + max(len(improved) - SHOWN, 0)
        if hidden:
            print(f"        ... {hidden} more: {measured_path}")
        failed |= bool(regressions)
        if update and tight != ratchet:
            ratchet_dir.mkdir(parents=True, exist_ok=True)
            write_ratchet(path, tight)
            print(f"        wrote {path.as_posix()}")
    print("client gate: " + ("REGRESSION" if failed else "green"))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
