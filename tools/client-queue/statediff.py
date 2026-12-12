"""Lanes A-G: open statediff findings of the gate's last run, grouped by owner instead of by row.

Groups: a material value/keyword mismatch by shader (lane A), a vanilla material ours never made by
shader (lane B), vanilla-only lights (lane J) and draws by shader (lane G), everything else by section +
name prefix, routed by LANES. The newest run only.
"""
import collections
import json
import re

from common import GATE, ROOT, row, todo

# First match wins; the fallback is the renderer lane.
LANES = [
    ("E", re.compile(r"water|ocean|caustic|shore|foam", re.I)),
    ("C", re.compile(r"TOD_|cloud|fog|atmosphere|ambient|sky|sun|moon|star|haze|weather|climate|render_settings", re.I)),
    ("D", re.compile(r"terrain|splat|grass|foliage|biome|topology", re.I)),
]
PREFIX = re.compile(r"^_?[A-Za-z0-9]+")


def group_of(finding):
    """(lane, group) of one open finding."""
    section, _, rest = finding["key"].partition(".")
    if section == "materials":
        shader = rest.split("|", 1)[-1].split(".props.")[0].removesuffix(".keywords")
        if finding["kind"] == "only_a" and ".props." not in rest:
            return "B", f"material absent: {shader}"
        return "A", f"material values: {shader}"
    if section == "lights" and finding["kind"] == "only_a":
        return "J", "lights absent"
    if section == "draws":
        return "G", f"draws absent: {rest.split(' ', 1)[-1].split('|')[0]}"
    owner = rest.split(".")[0] if section in ("compute", "objects") else (PREFIX.match(rest) or [rest])[0]
    name = f"{section}.{owner}"
    lane = next((lane for lane, pattern in LANES if pattern.search(name)), "G")
    return lane, name


def main():
    runs = sorted(p for p in (GATE / "statediff").glob("*") if p.is_dir())
    if not runs:
        todo("C", "statediff open values", "no out/client/gate/statediff: task client:gate -- --only statediff")
        return
    groups = collections.defaultdict(lambda: [collections.Counter(), set(), None])
    for report in sorted(runs[-1].glob("*/*/report.json")):
        layer, scene = report.parts[-3:-1]
        data = json.loads(report.read_text(encoding="utf-8"))
        for finding in data["findings"]:
            if "allowed" in finding:
                continue
            group = groups[group_of(finding)]
            group[0][finding["kind"]] += 1
            group[1].add(scene)
            group[2] = group[2] or report.with_suffix(".md").relative_to(ROOT).as_posix()
    ranked = sorted(groups.items(), key=lambda g: (g[0][0], -sum(g[1][0].values())))
    for (lane, name), (kinds, scenes, report) in ranked:
        counts = ", ".join(f"{kind} {n}" for kind, n in sorted(kinds.items()))
        row(lane, name, f"{counts} over {len(scenes)} scenes ({runs[-1].name})", f"Grep the group's names in {report}")


if __name__ == "__main__":
    main()
