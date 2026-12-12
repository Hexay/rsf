"""Field sheets for the emitted set: every vanilla field an emitted body reads or writes, its owner group,
how its watch::Field registry entry gets made, and for hand-written ones the vanilla writers next to our
ports of them. Format and ownership rules: research/emit/FIELDS.md.

usage: python3 -I tools/emit-fields.py --emit out/emit/<run> --systems <unverified.tsv> --xref <dir>
           --truth out/truth/<build> --out out/emit/fields [--stubs crates/rsf-server/src/emit/fields/shared_claims.rs]
  <dir> holds all.reads / all.writes: `task rsre -- xref <build> reads|writes '*::*' | grep -e ' -> '`,
        and components.txt: `task rsre -- xref <build> subclasses UnityEngine.Component`
  <unverified.tsv>: `porttags unverified --status out/vectors-baseline/<sha>.json` (system, method, calls)
"""
import argparse, collections, json, os, re, subprocess

AGENT_GROUPS = {"electricity": "electricity", "vehicles": "vehicles", "ai": "ai", "turrets": "turrets_traps",
                "traps": "turrets_traps", "doors": "doors_vending_signs", "vending": "doors_vending_signs",
                "signs": "doors_vending_signs"}
BASE_TYPES = {"BaseNetworkable", "BaseEntity", "BaseCombatEntity", "BaseMountable", "BasePlayer", "BaseVehicle",
              "Item", "ItemContainer", "PlayerInventory"}
ENGINE = re.compile(r"^(System|UnityEngine|Unity|Mono|Microsoft|Newtonsoft)\.")
CAP = 40


def norm(t):
    return t.replace("+", ".").replace("/", ".")


def git(repo, *a):
    return subprocess.run(["git", "-C", repo, *a], capture_output=True, text=True, check=True).stdout


def trait_fields(path):
    """fn name -> (Type.field, access 'r'|'w', rust type, static) for the field accessors traits.rs declares."""
    out, doc = {}, None
    for line in open(path):
        if m := re.match(r"\s*/// (static )?field( set)? `([^`]+)`", line):
            doc = (norm(m.group(3)), "w" if m.group(2) else "r", bool(m.group(1)))
        elif (m := re.match(r"\s*fn (\w+)\((.*)\)\s*(?:->\s*(.+?))?\s*(?:where .*)?\{", line)) and doc:
            ty = m.group(3) if doc[1] == "r" else re.search(r"\bv:\s*(.+)$", m.group(2)).group(1)
            out[m.group(1)] = (doc[0], doc[1], (ty or "()").strip(), doc[2])
            doc = None
        elif not line.strip().startswith("///"):
            doc = None
    return out


def emitted_calls(path):
    body, cur = {}, None
    for line in open(path):
        if m := re.match(r"pub fn (emit_\w+)", line):
            cur = body.setdefault(m.group(1), set())
        elif cur is not None:
            cur.update(re.findall(r"\bcx\.(\w+)\(", line))
    return body


def method_tag(mtype, mname):
    """A compiler-made closure/iterator's site as the vanilla method that holds it (`Type.Method`)."""
    parts = []
    for p in norm(mtype).split("."):
        if m := re.match(r"<(\w+)>d__", p):
            mname = m.group(1)
            break
        if p.startswith("<>c"):
            break
        parts.append(p)
    if m := re.match(r"<(\w+)>", mname):
        mname = m.group(1)
    return ".".join(parts) + "." + mname


def xref_sites(path):
    """Type.field -> {method tag: raw method name}"""
    out = collections.defaultdict(dict)
    for line in open(path):
        m = re.match(r"(.*?)\(.*?\)\s+->\s+(\S+)\s+\[[^\]]+\]", line)
        if not m:
            continue
        mt, _, mn = m.group(1).rpartition("::")
        ft, _, fn = m.group(2).rpartition("::")
        out[f"{norm(ft)}.{fn}"][method_tag(mt, mn)] = mn
    return out


def truth_fields(truth):
    """(type short name, field) pairs truth holds values for."""
    have = set()
    ents = json.load(open(f"{truth}/entities.json"))
    chain = {e["path"]: e["typeChain"] for e in ents}
    def add(types, fields):
        for t in types:
            have.update((t, f) for f in fields)
    for e in ents:
        add(e["typeChain"], e["fields"])
    for p in json.load(open(f"{truth}/basefields.json"))["prefabs"]:
        add(chain.get(p["path"], ()), p["fields"])
    for p in json.load(open(f"{truth}/components.json"))["prefabs"]:
        for c in p.get("components") or ():
            add([c.get("$type", "")], [k for k in c if not k.startswith("$")])
    return have


def registry(repo):
    """The `watch::Field` and `watch::Static` paths registered: `Field {`/`Static {` literals (a `concat!`
    path's literals joined), the `"path" => |…|` entries of vector/part.rs's field macros and of the brain
    accessors' `rows!` and `*_REFS` name lists, and a `*_field!("path", …)` / `*_cache!("path", …)` call's
    leading path."""
    fields, statics, kind, in_macro = set(), set(), None, False
    for line in git(repo, "grep", "-h", "", "--", "crates/rsf-server/src").splitlines():
        if m := re.search(r"\b(Field|Static) \{", line):
            kind = m.group(1)
        if re.search(r"\b(\w+_(fields|consts)|rows)!\s*[({]", line) and "macro_rules" not in line:
            in_macro = True
        out = fields if kind == "Field" or in_macro else statics
        if m := re.search(r"\bconst \w+_REFS: \[&str; \d+\] = \[(.*)\];", line):
            fields.update(re.findall(r'"([^"]+)"', m.group(1)))
        elif m := re.search(r'\b\w+_(?:field|cache)!\(\s*"([^"]+)"', line):
            fields.add(m.group(1))
        elif m := re.search(r'path:\s*"([^"]+)"', line):
            out.add(m.group(1))
        elif m := re.search(r"path:\s*concat!\(([^)]*)\)", line):
            out.add("".join(re.findall(r'"([^"]*)"', m.group(1))))
        elif in_macro and (m := re.match(r'\s*"([^"]+)"\s*=>\s*\|', line)):
            fields.add(m.group(1))
        if in_macro and line.strip() in ("});", "}"):
            in_macro = False
    return fields, statics


def nested_path(ty, fname, comps):
    """A struct field held by a component (`BaseCombatEntity.Pickup.enabled`): its part path off the
    host (`pickup.enabled`, the holding field named as its type); None otherwise."""
    outer, _, inner = ty.rpartition(".")
    holder = inner[:1].lower() + inner[1:]
    if outer in comps and ty not in comps and f"{outer}.{holder}" in KNOWN_FIELDS:
        return f"{holder}.{fname}"
    return None


KNOWN_FIELDS = set()  # every `Type.field` the build reads or writes (main fills it from the xref)


def markers(repo):
    """`Type.field`s a hand entry claims with its `/// field:` marker (the generated claims excluded)."""
    out = set()
    for l in git(repo, "grep", "-h", "-E", r"^\s*///\s*field:", "--", "crates/rsf-server/src", ":!**/shared_claims.rs").splitlines():
        out.add(norm(l.split("field:", 1)[1].strip()))
    return out


def hand(key, fname, static, fields, statics, comps, marked, shared_name):
    """`shared_name`: other sheet types have a field of this name, so a bare registered path doesn't say which."""
    if key in marked:
        return True
    if static:
        return any(key == p or key.endswith("." + p) for p in statics)
    if (p := nested_path(key.rsplit(".", 1)[0], fname, comps)) and p in fields:
        return True
    if shared_name:
        return False
    # a component's field registers per slot: `_components.<i>.<field>` (npc/networking.rs)
    return fname in fields or any(p.startswith("_components.") and p.endswith("." + fname) for p in fields)


def components(path):
    """Every UnityEngine.Component subclass (`xref subclasses` tree) → its base: the types with a registry path."""
    name = lambda s: norm(re.sub(r"`\d+", "", s))
    return {name(m.group(1)): name(m.group(2)) for l in open(path) if (m := re.match(r"\s*(\S+)\s+:\s+(\S+)", l))}


# animal/brain/vector.rs PARTS: vector parts the brain owners read and restore, component or not
BRAIN_PARTS = {"Rust.Ai.Gen2.SenseComponent", "Rust.Ai.Gen2.RustNavMeshAgent", "NPCNetworking"}
# Gen1 brain components: ours keeps their state in npc/brain behind `Excl` too
GEN1_BRAIN = {"BaseAIBrain", "BaseNavigator"}
# npc/brain/vector.rs PARTS that are plain classes the Gen1 brain holds
GEN1_BRAIN_PLAIN = {"AIBrainSenses"}


def derives(ty, bases, comps):
    seen = set()
    # a generic's arity stripped can make a type its own base (EntityComponent`1 : EntityComponent)
    while ty in comps and ty not in seen:
        if ty in bases:
            return True
        seen.add(ty)
        ty = comps[ty]
    return False


def entry(ty, static, comps):
    """Where a hand entry for a field of `ty` goes (research/emit/FIELDS.md § Entry); None: a plain class."""
    if static:
        return "watch::Static"
    if ty in BRAIN_PARTS | GEN1_BRAIN_PLAIN or ty.startswith("Rust.Ai.Gen2.") and ty in comps or derives(ty, GEN1_BRAIN, comps):
        return "brain::vector"
    return "watch::Field" if ty in comps or nested_path(ty, "", comps) else None


def port_sites(repo):
    out = collections.defaultdict(list)
    for l in git(repo, "grep", "-n", "-E", r"///\s*port:", "--", "crates").splitlines():
        file, line, text = l.split(":", 2)
        for t in re.findall(r"port:\s*([\w.+`<>]+)", text):
            out[norm(re.sub(r"\(.*", "", t))].append(f"{file}:{line}")
    return out


def classify(key, reads, writes, truth, ty):
    # ConsoleGen's setter lambdas write a [ServerVar] declared outside ConVar.* (IOEntity.backtracking)
    if ty.startswith("ConVar.") or any(w.startswith("ConsoleGen.") for w in writes.get(key, {})):
        return "convar", "core"
    if any(mn == "Save" for mn in reads.get(key, {}).values()):
        return "saved", "gen"
    ws = set(writes.get(key, {}).values())
    if ws <= {".ctor", ".cctor"}:
        if (ty.rsplit(".", 1)[-1], key.rsplit(".", 1)[1]) in truth:
            return "constant", "gen"
        # not in truth: a static initializer's, a field initializer's, or a serialized value truth lacks
        return ("cctor" if ".cctor" in ws else "ctor" if ws else "asset"), "todo"
    return "runtime", "todo"


def owner(ty, groups):
    if ty.rsplit(".", 1)[-1] in BASE_TYPES or len(groups) > 1:
        return "shared"
    return next(iter(groups), "other")


def main():
    ap = argparse.ArgumentParser()
    for a in ("emit", "systems", "xref", "truth", "out"):
        ap.add_argument(f"--{a}", required=True)
    ap.add_argument("--repo", default=".")
    ap.add_argument("--stubs")
    o = ap.parse_args()

    fields = trait_fields(f"{o.emit}/traits.rs")
    body = emitted_calls(f"{o.emit}/emitted.rs")
    tag_of = {r["Fn"]: norm(r["Tag"]) for r in json.load(open(f"{o.emit}/report.json"))["rows"] if r["Error"] is None}
    system = {norm(m): s for s, m, _ in (l.rstrip("\n").split("\t") for l in open(o.systems))}
    reads, writes = xref_sites(f"{o.xref}/all.reads"), xref_sites(f"{o.xref}/all.writes")
    KNOWN_FIELDS.update(reads, writes)
    truth, ports = truth_fields(o.truth), port_sites(o.repo)
    comps = components(f"{o.xref}/components.txt")
    bind = git(o.repo, "grep", "-h", "", "--", "crates/rsf-server/src/emit/bind")
    bound = set(re.findall(r"\bfn (\w+)\s*[<(]", bind))
    reg_fields, reg_statics = registry(o.repo)
    marked = markers(o.repo)

    F = {}
    for fn, called in body.items():
        tag = tag_of.get(fn)
        if tag is None:
            continue
        for name in called:
            if name not in fields:
                continue
            key, acc, rty, static = fields[name]
            if ENGINE.match(key) or "." not in key:
                continue
            f = F.setdefault(key, {"acc": set(), "rty": None, "fns": set(), "groups": set(), "names": set(), "static": static})
            f["acc"].add(acc)
            f["names"].add(name)
            f["rty"] = f["rty"] if acc == "w" and f["rty"] else rty
            f["fns"].add(tag)
            if g := AGENT_GROUPS.get(system.get(tag, "")):
                f["groups"].add(g)

    names = collections.Counter(k.rsplit(".", 1)[1] for k in F)
    rows = []
    for key, f in F.items():
        ty, fname = key.rsplit(".", 1)
        kind, status = classify(key, reads, writes, truth, ty)
        if f["names"] & bound:
            status = "bound"
        elif status == "todo" and hand(key, fname, f["static"], reg_fields, reg_statics, comps, marked, names[fname] > 1):
            status = "hand"
        elif status == "todo" and entry(ty, f["static"], comps) is None:
            # a plain class's `this` is H::Obj: reads come from the vector's pre (bind/obj.rs), no registry entry
            status = "obj"
        rows.append((owner(ty, f["groups"]), ty, fname, f["rty"], kind, status, f, key))
    rows.sort(key=lambda r: r[:3])

    os.makedirs(o.out, exist_ok=True)
    with open(f"{o.out}/sheet.tsv", "w") as out:
        out.write("group\tType\tfield\trust type\tkind\tstatus\tfns\taccess\tentry\n")
        for g, ty, fname, rty, kind, status, f, _ in rows:
            ent = entry(ty, f["static"], comps) if status == "todo" else "-"
            out.write(f"{g}\t{ty}\t{fname}\t{rty}\t{kind}\t{status}\t{len(f['fns'])}\t{''.join(sorted(f['acc']))}\t{ent}\n")

    emitted_tags = set(tag_of.values())
    by_type = collections.defaultdict(list)
    for r in rows:
        if r[5] == "todo":
            by_type[(r[0], r[1])].append(r)
    for (g, ty), rs in by_type.items():
        os.makedirs(f"{o.out}/{g}", exist_ok=True)
        with open(f"{o.out}/{g}/{ty}.md", "w") as out:
            out.write(sheet_md(g, ty, rs, writes, ports, emitted_tags, comps))

    if o.stubs:
        shared = [r for r in rows if r[0] == "shared" and r[5] == "todo"]
        with open(o.stubs, "w") as out:
            out.write(stubs_rs(shared))

    tally = collections.Counter((r[0], r[4], r[5]) for r in rows)
    groups = sorted({r[0] for r in rows})
    print(f"{'group':<22}{'fields':>7}{'gen':>6}{'bound':>6}{'hand':>6}{'todo':>6}{'todo runtime':>14}")
    for g in groups:
        n = lambda s: sum(v for (gg, _, st), v in tally.items() if gg == g and st == s)
        rt = sum(v for (gg, k, st), v in tally.items() if gg == g and st == "todo" and k == "runtime")
        tot = sum(v for (gg, _, _), v in tally.items() if gg == g)
        print(f"{g:<22}{tot:>7}{n('gen'):>6}{n('bound'):>6}{n('hand'):>6}{n('todo'):>6}{rt:>14}")


def sheet_md(g, ty, rs, writes, ports, emitted_tags, comps):
    lines = [f"# {ty} ({g})", "", "Fields emitted bodies use with no registry entry yet. Writers: vanilla `Type.Method`s",
             "storing the field, our `/// port:` site of each, `emitted` when its body is in the emitted set.", ""]
    for _, _, fname, rty, kind, _, f, key in rs:
        lines += [f"## {fname}: `{rty}`", "", f"- kind: {kind}; access by emitted fns: {''.join(sorted(f['acc']))}; entry: {entry(ty, f['static'], comps)}"]
        uses = sorted(f["fns"])
        lines.append(f"- used by {len(uses)}: " + ", ".join(f"`{u}`" for u in uses[:CAP]) + (f", +{len(uses) - CAP}" if len(uses) > CAP else ""))
        ws = sorted(writes.get(key, {}))
        lines += ["", "| writer | our port | emitted |", "|---|---|---|"]
        for w in ws[:CAP]:
            lines.append(f"| `{w}` | {', '.join(ports.get(w, [])[:3]) or '-'} | {'yes' if w in emitted_tags else ''} |")
        if len(ws) > CAP:
            lines.append(f"| +{len(ws) - CAP} more | | |")
        lines.append("")
    return "\n".join(lines)


def stubs_rs(shared):
    out = ["//! @generated by tools/emit-fields.py --stubs: the shared fields with no entry yet, claimed for",
           "//! shared.rs (research/emit/FIELDS.md). Never edit; a written entry drops out on the next run.", ""]
    out += [f"/// field: {ty}.{fname}" for _, ty, fname, *_ in shared]
    out += ["#[allow(dead_code)]", "const TODO: () = ();", ""]
    return "\n".join(out)


if __name__ == "__main__":
    main()
