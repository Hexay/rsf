"""rsf-client msg test log -> gate rows (stdout), or the untyped RPC names (--rows, for the queue).

usage: msg.py <msg.log> [--rows]
Reads the `msg taps:`, `msg send:`, `msg server:` and `msg open:` lines of crates/rsf-client/tests/msg_*.rs
(docs/client/MESSAGES.md § Gate).
"""
import pathlib
import re
import sys


def numbers(line):
    """{'rpc messages': 5507, 'typed': ...}: every `<n> <words>` of a summary line; a repeated label keeps the first."""
    found = {}
    for n, label in re.findall(r"(\d+) ([a-z][a-z -]*[a-z])", line.split(":", 1)[1]):
        found.setdefault(label, int(n))
    return found


def line_of(text, prefix):
    return next((line for line in text.splitlines() if line.startswith(prefix + ":")), None)


def open_names(text):
    """(name, seen, layouts, writer) of every census name without a typed decoder, most seen first."""
    rows = [line.split("\t")[1:] for line in text.splitlines() if line.startswith("msg open:\t")]
    return [(name, int(seen), layouts, writer) for name, seen, layouts, writer in rows]


def gate_rows(text):
    taps, send, server = (line_of(text, p) for p in ("msg taps", "msg send", "msg server"))
    if taps is None or "SKIPPED" in taps:
        return [("-", "skip", "no captures under out/tap (docs/net/TAP.md)")]
    rows = []
    t = numbers(taps)
    census = numbers("x:" + taps.split("census", 1)[1])
    rows.append(("taps.typed_permille", "floor", t["typed"] * 1000 // max(t["rpc messages"], 1)))
    rows.append(("taps.console_typed", "floor", t["console typed"]))
    rows.append(("taps.errors", "ceiling", t["errors"]))
    rows.append(("taps.unknown", "ceiling", t["unknown"]))
    rows.append(("taps.kinds_untyped", "ceiling", t["kinds seen"] - t["kinds typed"]))
    rows.append(("census.typed", "floor", census["typed"]))
    rows.append(("census.untyped", "ceiling", census["names"] - census["typed"]))
    if send is not None and "SKIPPED" not in send:
        rows.append(("send.rebuilt", "floor", numbers(send)["client packets rebuilt byte-exact"]))
    if server is not None:
        s = numbers(server)
        rows.append(("server.errors", "ceiling", s["errors"]))
        rows.append(("server.unknown", "ceiling", s["unknown"]))
    return rows


def main():
    sys.stdout.reconfigure(newline="\n")
    text = pathlib.Path(sys.argv[1]).read_text(encoding="utf-8", errors="replace")
    if "--rows" in sys.argv:
        for row in open_names(text):
            print("\t".join(str(c) for c in row))
        return
    for key, kind, value in gate_rows(text):
        print(f"msg\t{key}\t{kind}\t{value}")


if __name__ == "__main__":
    main()
