"""Field sheets for the emitted set: every vanilla field an emitted body reads or writes, its owner group,
how its watch::Field registry entry gets made, and for hand-written ones the vanilla writers next to our
ports of them. Format and ownership rules: research/emit/FIELDS.md.

usage: python3 -I tools/emit-fields.py --emit out/emit/<run> --systems <unverified.tsv> --xref <dir>
           --truth out/truth/<build> --out out/emit/fields [--stubs crates/rsf-server/src/emit/fields/shared_claims.rs]
           [--paths crates/rsf-server/src/emit/generated/field_paths.rs]
  <dir> holds all.reads / all.writes: `task rsre -- xref <build> reads|writes '*::*' | grep -e ' -> '`,
        and components.txt: `task rsre -- xref <build> subclasses UnityEngine.Component`;
        --paths also reads ctor-values.tsv there: `task rsre -- xref <build> ctor-values`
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


def registering_macros(text):
    """`macro_rules!` name -> "Field" | "Static": a macro whose body builds a `Field {` / `Static {`,
    itself or through another such macro. A name defined in several files takes Field if any does."""
    bodies = collections.defaultdict(list)
    for m in re.finditer(r"macro_rules!\s*(\w+)\s*\{", text):
        depth, i = 1, m.end()
        while depth and i < len(text):
            depth += {"{": 1, "}": -1}.get(text[i], 0)
            i += 1
        bodies[m.group(1)].append(text[m.end():i])
    kinds = {}
    while True:
        new = {}
        for name, bs in bodies.items():
            found = {k for b in bs for k in re.findall(r"\b(Field|Static) \{", b)}
            found |= {kinds[c] for b in bs for c in re.findall(r"\b(\w+)!", b) if c in kinds and c != name}
            if found:
                new[name] = "Field" if "Field" in found else "Static"
        if new == kinds:
            # the brain accessors' by-name lists (no Field of their own)
            return {**kinds, "rows": "Field"}
        kinds = new


def balance(line):
    """Brackets opened minus closed on a line, string literals and comments aside."""
    code = re.sub(r'"(?:\\.|[^"\\])*"', '""', line).split("//", 1)[0]
    return sum(code.count(c) for c in "({[") - sum(code.count(c) for c in ")}]")


def registry(repo):
    """The `watch::Field` and `watch::Static` paths registered: `Field {`/`Static {` literals (a `concat!`
    path's literals joined), `*_REFS` name lists, and the paths handed to a registering macro
    ([`registering_macros`]): each `"path" =>` / `"path":` entry of its block, else its leading literal
    (`class_fields!("BuildingBlock", Block { "lastGrade" => … })`: the class, not a path)."""
    files = git(repo, "ls-files", "--", "crates/rsf-server/src/*.rs").split()
    text = "\n".join(open(os.path.join(repo, f)).read() for f in files)
    macros = registering_macros(text)
    entry = re.compile(r'"([^"]+)"(?:\s+as\s+\w+)?\s*(?:=>|:)')
    fields, statics, kind, block = set(), set(), None, None
    for line in text.splitlines():
        if m := re.search(r"\b(Field|Static) \{", line):
            kind = m.group(1)
        out = fields if kind == "Field" else statics
        call = re.search(r"\b(\w+)!\s*[({\[]", line)
        if call and call.group(1) in macros and "macro_rules" not in line:
            dest = fields if macros[call.group(1)] == "Field" else statics
            rest = line[call.end():]
            lead = m.group(1) if (m := re.match(r'\s*"([^"]+)"', rest)) else None
            entries = set(entry.findall(rest[m.end():] if lead else rest))
            dest.update(entries)
            depth = 1 + balance(rest)
            if depth > 0:
                block = (dest, entries, lead)
            elif lead and not entries:
                dest.add(lead)
            continue
        if block is not None:
            dest, entries, lead = block
            if m := entry.match(line.lstrip()):
                dest.add(m.group(1))
                entries.add(m.group(1))
            depth += balance(line)
            if depth <= 0:
                if lead and not entries:
                    dest.add(lead)
                block = None
            continue
        if m := re.search(r"\bconst \w+_REFS: \[&str; \d+\] = \[(.*)\];", line):
            fields.update(re.findall(r'"([^"]+)"', m.group(1)))
        elif m := re.search(r'path:\s*"([^"]+)"', line):
            out.add(m.group(1))
        elif m := re.search(r"path:\s*concat!\(([^)]*)\)", line):
            out.add("".join(re.findall(r'"([^"]*)"', m.group(1))))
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
    # generated where the Save copies it as is: tools/emit-saved.py
    if any(mn == "Save" for mn in reads.get(key, {}).values()):
        return "saved", "todo"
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
    ap.add_argument("--paths")
    o = ap.parse_args()

    fields = trait_fields(f"{o.emit}/traits.rs")
    body = emitted_calls(f"{o.emit}/emitted.rs")
    tag_of = {r["Fn"]: norm(r["Tag"]) for r in json.load(open(f"{o.emit}/report.json"))["rows"] if r["Error"] is None}
    system = {norm(m): s for s, m, _ in (l.rstrip("\n").split("\t") for l in open(o.systems))}
    reads, writes = xref_sites(f"{o.xref}/all.reads"), xref_sites(f"{o.xref}/all.writes")
    KNOWN_FIELDS.update(reads, writes)
    cv = f"{o.xref}/ctor-values.tsv"
    ctors = ctor_values(cv) if os.path.exists(cv) else {}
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
        if kind == "ctor" and key in ctors:
            status = "gen"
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
    if o.paths:
        with open(o.paths, "w") as out:
            out.write(paths_rs(rows, ctors, truth_constants(o.truth, writes)))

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


def ctor_values(path):
    """`rsre xref <build> ctor-values` rows: {Type.field: [(ctor type, json literal)]}."""
    out = collections.defaultdict(list)
    for line in open(path):
        parts = line.rstrip("\n").split("\t")
        if len(parts) == 3:
            ctor, field, value = parts
            out[norm(field.replace("::", "."))].append((norm(ctor), value))
    return out


def rust_str(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def truth_constants(truth, writes):
    """(prefab's class, field) for every serialized entity field no chain type's code writes past a ctor:
    what a hand port reads as a constant too (the oracle's unset pre fields, PlanterBox.PlantPot)."""
    written = {(k.rsplit(".", 1)[0].rsplit(".", 1)[-1], k.rsplit(".", 1)[1])
               for k, ms in writes.items() if set(ms.values()) - {".ctor", ".cctor"}}
    out = set()
    for e in json.load(open(f"{truth}/entities.json")):
        chain = e["typeChain"] + ["BaseNetworkable"]
        out.update((chain[0], f) for f in e["fields"] if not any((t, f) in written for t in chain))
    return out


def paths_rs(rows, ctors, extra=()):
    """The `constant` fields (declaring type's short name, as truth's typeChain names it), plus `extra`,
    and the `ctor` fields' initializer literals per ctor type, for crates/rsf-server/src/emit/fields/constants.rs."""
    short = lambda t: t.rsplit(".", 1)[-1]
    keys = sorted({(short(ty), fname) for _, ty, fname, _, kind, *_ in rows if kind == "constant"} | set(extra))
    lits = sorted({(short(c), fname, v) for _, ty, fname, _, kind, _, _, key in rows if kind == "ctor" for c, v in ctors.get(key, ())})
    out = ["// @generated by tools/emit-fields.py --paths (emit/fields/constants.rs). Never edit.",
           "/// Entity fields vanilla never writes past a ctor, with a truth value.",
           "pub const CONSTANTS: &[(&str, &str)] = &["]
    out += [f'    ("{t}", "{f}"),' for t, f in keys]
    out += ["];", "", "/// The rest of those fields (not serialized): (ctor's type, field, the literal it stores, as JSON).",
            "pub const CTOR: &[(&str, &str, &str)] = &["]
    out += [f'    ("{t}", "{f}", {rust_str(v)}),' for t, f, v in lits]
    out += ["];", ""]
    return "\n".join(out)


if __name__ == "__main__":
    main()
