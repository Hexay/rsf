#!/usr/bin/env python3
"""Prints the exported font stems a scenario file can use (comma separated): static atlases whose
fallback and weight chains are all on disk. usage: tmp_fonts.py [fonts dir]"""
import json
import sys
from pathlib import Path

root = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[2] / "out/uioracle/fonts"
tables = {p.stem: json.loads(p.read_text(encoding="utf-8")) for p in root.glob("*.json") if p.stem not in ("index", "tmp-settings")}


def reach(stem: str, seen: set) -> bool:
    if stem in seen:
        return True
    if stem not in tables:
        return False
    seen.add(stem)
    t = tables[stem]
    refs = [f for f in t.get("m_FallbackFontAssetTable", []) if f]
    refs += [w[k] for w in t.get("m_FontWeightTable", []) for k in ("regularTypeface", "italicTypeface") if w.get(k)]
    return all(reach(r, seen) for r in refs)


print(",".join(sorted(s for s, t in tables.items() if t.get("m_AtlasPopulationMode") == 0 and reach(s, set()))))
