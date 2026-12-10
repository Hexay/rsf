"""T8 binding rank: (unported + TODO(exact) + hand-only-vector fns) x census calls, per unbound type.
Inputs: out/census/<build>.json, an emit_vectors --nocapture log (hand-only rows), out/truth/<build>/convars.json,
`rsre emit` outputs (emitted.rs; field_bind/proto_bind/traits.rs beside each are read too), out/emit/unported.txt.
usage: python3 -I tools/emit-rank.py <repo> <census.json> <emitv.log> <convars.json> <out.tsv> <emitted.rs>..."""
import collections, glob, json, os, re, sys

repo, census, emitv, convars, dst, *emits = sys.argv[1:]
src = f"{repo}/crates/rsf-server/src"

calls = collections.Counter()
status = {}
for m in json.load(open(census))["Methods"]:
    calls[m["Name"]] += m["Total"]
    status.setdefault(m["Name"], m["Status"])

unported = set()
for l in open(f"{repo}/out/emit/unported.txt"):
    if "\t" in l and not l.startswith("#"):
        unported.add(l.split("\t")[0])

exact = set()
for p in glob.glob(f"{src}/**/*.rs", recursive=True):
    if "/emit/generated/" in p:
        continue
    tag = None
    for line in open(p, errors="replace"):
        m = re.match(r"\s*///\s*port:\s*([\w.<>`]+\.\w+)", line)
        if m:
            tag = m.group(1)
        if "TODO(exact)" in line and tag:
            exact.add(tag)

hand_only = set()
for l in open(emitv):
    m = re.match(r"(\S+): both \d+ \(\+\d+ via registry\) hand-only (\d+)", l)
    if m and int(m.group(2)) > 0:
        hand_only.add(m.group(1))

bound = {"null", "isinst", "str"}
for p in glob.glob(f"{src}/emit/bind/*.rs"):
    bound |= set(re.findall(r"\bfn\s+(\w+)\s*[<(]", open(p).read()))
dirs = {os.path.dirname(e) for e in emits} | {f"{src}/emit/generated"}
for d in dirs:
    for f in ("field_bind.rs", "proto_bind.rs"):
        if os.path.exists(f"{d}/{f}"):
            bound |= set(re.findall(r"\bfn\s+(\w+)\s*\(", open(f"{d}/{f}").read()))

statics = {}
for d in dirs:
    if not os.path.exists(f"{d}/traits.rs"):
        continue
    lines = open(f"{d}/traits.rs").read().splitlines()
    for doc, fn in zip(lines, lines[1:]):
        m = re.match(r"\s*/// static field (set )?`([^`]+)`", doc)
        f = re.match(r"\s*fn (\w+)\(", fn)
        if m and f:
            statics[f.group(1)] = m.group(2)
registered = set()
for p in glob.glob(f"{src}/**/*.rs", recursive=True):
    registered |= set(re.findall(r'Static\s*\{\s*path:\s*"([^"]+)"', open(p, errors="replace").read()))
sources = {c.get("source") for c in json.load(open(convars)) if c.get("variable")}

def resolvable(path):
    return path in registered or path in sources or re.sub(r"\._(\w+)$", r".\1", path) in sources

emitted = {}
for e in emits:
    for chunk in re.split(r"\n(?=/// emit: )", open(e).read()):
        m = re.match(r"/// emit: (\S+) .*\npub fn emit_(\w+)", chunk)
        if m:
            emitted.setdefault(m.group(2), (m.group(1), chunk))

def ty(member):
    member = member[4:] if member.startswith("set_") else member
    return "Core." + member if "__" not in member else member.split("__")[0]

why = {}
need = {}
members = collections.defaultdict(set)
for name, (tag, body) in emitted.items():
    kinds = [k for k, s in (("unported", unported), ("exact", exact), ("hand-only", hand_only)) if tag in s]
    if not kinds:
        continue
    types = set()
    for mb in set(re.findall(r"\bcx\.(\w+)\(", body)) | set(re.findall(r"\bC::(\w+)\(", body)):
        if mb in emitted:
            continue
        if mb in statics:
            if not resolvable(statics[mb]):
                types.add("static:" + statics[mb])
            continue
        if mb not in bound:
            types.add(ty(mb))
            members[tag].add(mb)
    why[tag] = kinds
    need[tag] = (types, "todo!(" in body)

completes = collections.defaultdict(list)
share = collections.Counter()
for tag, (types, todo) in need.items():
    if not types:
        continue
    for t in types:
        share[t] += calls[tag] / len(types)
    if len(types) == 1 and not todo:
        completes[next(iter(types))].append(tag)

rows = []
for t in set(share) | set(completes):
    done = completes.get(t, [])
    rows.append((sum(calls[f] for f in done), len(done), share[t], t, done))
rows.sort(key=lambda r: (-r[0], -r[2]))
ready = sorted((calls[t], t) for t, (s, todo) in need.items() if not s and not todo)
with open(dst, "w") as o:
    o.write("# completes_calls\tcompletes_fns\tshare_calls\tbinding\tfns (kinds)\tmembers to bind (fns needing each)\n")
    for c, n, s, t, done in rows:
        top = sorted(done, key=lambda f: -calls[f])[:6]
        ms = collections.Counter(m for f in done for m in members[f])
        o.write(f"{c}\t{n}\t{s:.0f}\t{t}\t{' '.join(f'{f}({"+".join(why[f])})' for f in top)}\t{' '.join(f'{m}:{k}' for m, k in ms.most_common())}\n")
k = collections.Counter(x for v in why.values() for x in v)
print(f"targets with an emitted body: {len(need)} ({dict(k)}); todo-free and fully bound already: {len(ready)}")
print("top by completed calls:")
for c, n, s, t, done in rows[:25]:
    print(f"  {c:>11} {n:3d} fns  share {s:>11.0f}  {t}")
print("ready (bound, todo-free), top calls:", " ".join(f"{t}:{c}" for c, t in sorted(ready, reverse=True)[:15]))
