"""Decode one text vector for reading. usage: tmp_show.py <vectors.jsonl> [index|src] [chars|lines|mesh]"""
import json
import struct
import sys


def floats(h):
    out = []
    for i in range(0, len(h), 8):
        bits = int(h[i:i + 8], 16)
        v = struct.unpack(">f", bytes.fromhex(h[i:i + 8]))[0]
        out.append(bits if 0 < bits < 0x00800000 or bits >= 0xFF800000 else round(v, 4))
    return out


def main():
    path, pick = sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "0"
    what = sys.argv[3] if len(sys.argv) > 3 else "lines"
    for i, line in enumerate(open(path, encoding="utf-8")):
        d = json.loads(line)
        if str(i) != pick and d["src"] != pick:
            continue
        p = d["post"]
        print(d["src"], json.dumps(d["pre"]))
        print("n", p["n"], "state", floats(p["state"]), "pref", [floats(x) for x in p["pref"]])
        print("words", p["words"], "pages", [floats(x) for x in p["pages"]], "mesh quads", [len(m) // 320 for m in p["mesh"]])
        if what == "mesh":
            for m in p["mesh"]:
                for q in range(0, len(m), 80):
                    print(" ", floats(m[q:q + 72]), m[q + 72:q + 80])
        else:
            for r in p[what]:
                print(" ", floats(r))


main()
