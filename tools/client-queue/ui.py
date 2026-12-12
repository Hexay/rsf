"""Lane L: UI types with unported methods = rsre's client index minus `/// port:` tags in the UI crates.

One row per type (a method family), assemblies in port order, biggest IL first. Not counted:
compiler-generated methods, constructors, and bodies under MIN_IL bytes (accessors).
"""
import collections
import json
import re

from common import ROOT, row, todo

ASSEMBLIES = [
    "Facepunch.Flexbox", "Rust.UI", "UnityEngine.UI", "UnityEngine.UIModule", "Unity.TextMeshPro",
    "UnityEngine.TextCoreTextEngineModule", "UnityEngine.TextCoreFontEngineModule", "UnityEngine.TextRenderingModule",
    "UIEffect", "LeTai.TrueShadow", "Coffee.UIParticle", "com.olegknyazev.softmask", "RTLTMPro", "CurvedTextMeshPro",
    "Rust.UI.Toolkit",
]
MIN_IL = 24
TAG = re.compile(r"/// port: ([^\s]+)")
LOCAL_FN = re.compile(r"<(\w+)>g__(\w+)\|.*")


def port_tags():
    tags = set()
    for crate in [ROOT / "crates/rsf-flexbox", *ROOT.glob("crates/rsf-ugui*")]:
        for source in crate.rglob("*.rs"):
            tags.update(TAG.findall(source.read_text(encoding="utf-8")))
    return tags


def tag_names(method):
    kind = method["Type"].split("/")[0].split(".")[-1]
    name = LOCAL_FN.sub(r"\1.\2", method["Key"].split("::", 1)[1].split("(")[0])
    return {f"{kind}.{name}", f"{kind}.{re.sub(r'^[gs]et_', '', name)}"}


def main():
    indexes = sorted(ROOT.glob("out/decomp/*/client-index.json"))
    if not indexes:
        todo("L", "unported UI methods", "no out/decomp/<build>/client-index.json: task rsre -- snapshot <dir> --client-only")
        return
    build = indexes[-1].parent.name
    tags = port_tags()
    families = collections.defaultdict(lambda: [0, 0, 0])
    for method in json.loads(indexes[-1].read_text(encoding="utf-8"))["Methods"]:
        name = method["Key"].split("::", 1)[1]
        if method["Assembly"] not in ASSEMBLIES or method["Generated"] or name.startswith(".c") or method["IlSize"] < MIN_IL:
            continue
        if method["Type"].startswith("UnitySourceGenerated"):
            continue
        family = families[(ASSEMBLIES.index(method["Assembly"]), method["Type"].split("/")[0])]
        family[0] += 1
        if not tag_names(method) & tags:
            family[1] += 1
            family[2] += method["IlSize"]
    open_families = [(key, counts) for key, counts in families.items() if counts[1]]
    for (order, kind), (total, unported, il) in sorted(open_families, key=lambda f: (f[0][0], -f[1][2])):
        assembly, short = ASSEMBLIES[order], kind.split(".")[-1]
        row("L", f"{assembly}:{kind}", f"{unported} of {total} methods unported, {il} IL bytes (build {build})",
            f"sh tools/uioracle/run.sh refs --dll {assembly} --surface {short} --methods")


if __name__ == "__main__":
    main()
