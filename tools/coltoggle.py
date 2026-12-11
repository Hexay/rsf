"""Runtime collider toggles in vanilla: SetActive / `.enabled =` on an entity class's field inside its
lifecycle methods (and same-class methods they call, one level), joined with truth (entity types,
field paths) and the collider library's part paths. research/collider-toggles.md is its table.

usage: python3 -I tools/coltoggle.py [BUILD] [PPTH]   (default 26139947, out/physics/BUILD/colliders5.ppth)
TSV: class, method, field, field type, statement, prefabs, parts under the field, types on a det-* map."""
import collections, glob, json, os, re, struct, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BUILD = sys.argv[1] if len(sys.argv) > 1 else '26139947'
PPTH = sys.argv[2] if len(sys.argv) > 2 else f'{ROOT}/out/physics/{BUILD}/colliders5.ppth'
DEC = f'{ROOT}/out/decomp/{BUILD}/src/Assembly-CSharp'
TR = f'{ROOT}/out/truth/{BUILD}'
METHODS = {'InitShared', 'ServerInit', 'PostServerLoad', 'FixedUpdate', 'Update', 'OnFlagsChanged', 'ServerUpdate',
           'PostInitShared', 'Load', 'OnDeployed', 'LateUpdate', 'Spawn', 'OnParentChanging', 'DoServerDestroy'}

src = {p: open(p, encoding='utf-8', errors='replace').read() for p in glob.glob(f'{DEC}/**/*.cs', recursive=True)}

brace = re.compile(r'[{}]')


def block(t, i):
    """Text from the '{' at or after i through its matching '}'."""
    i = t.find('{', i)
    depth = 0
    for m in brace.finditer(t, i):
        depth += 1 if m.group() == '{' else -1
        if depth == 0:
            return t[i:m.end()]
    return t[i:]


# top-level classes only (column 0), so base chains resolve
cls_re = re.compile(r'^(?:public|internal)?\s*(?:abstract |sealed |static |partial )*class (\w+)(?:<[^>]*>)?\s*(?::\s*([\w\.<>]+))?', re.M)
lazy, classes = {}, {}
for p, t in src.items():
    for m in cls_re.finditer(t):
        lazy.setdefault(m.group(1), (m.group(2), p, m.end()))


def cls(c):
    if c not in classes and c in lazy:
        base, p, at = lazy[c]
        classes[c] = (base, block(src[p], at))
    return classes.get(c)


field_re = re.compile(r'^\t(?:\[[^\]]*\]\s*)*(?:public|private|protected|internal)\s+(?:readonly |static )*([\w\.<>\[\], ]+?)\s+(\w+)\s*(?:=[^;]*)?;', re.M)


def fields(c):
    out = {}
    while cls(c):
        base, body = cls(c)
        for m in field_re.finditer(body):
            out.setdefault(m.group(2), m.group(1).strip())
        c = base
    return out


def methods(body):
    out = {}
    for m in re.finditer(r'^\t(?:public|private|protected|internal)[^\n(]*?\s(\w+)\(([^)]*)\)\s*\n\t\{', body, re.M):
        out.setdefault(m.group(1), block(body, m.end() - 1))
    return out


tog = re.compile(r'([\w\.\[\]]+?)\.(?:gameObject\.)?(SetActive\(([^;]*)\)|enabled\s*=\s*([^;]*));')


def resolve(var, before, flds, depth=0):
    """The field a receiver comes from, through foreach / assignment locals (`before`: the method text up to the use)."""
    segs = [x for x in re.split(r'[\.\[]', var) if x]
    if segs and segs[0] in ('base', 'this'):
        segs = segs[1:]
    if not segs:
        return None
    root = segs[0]
    if root in flds:
        return root
    if depth > 4:
        return None
    # the binding nearest before the use: decompiled locals like `array` are reassigned
    cands = list(re.finditer(r'foreach \([\w<>\[\]]+ ' + re.escape(root) + r' in ([\w\.]+)\)', before))
    cands += list(re.finditer(r'(?:^|[\s(])' + re.escape(root) + r' = ([\w\.]+)[;\[\.]', before))
    if not cands:
        return None
    m = max(cands, key=lambda m: m.start())
    return resolve(m.group(1), before[:m.start()], flds, depth + 1)


def ppth_parts(path):
    b, at = open(path, 'rb').read(), 8

    def u32():
        nonlocal at
        v = struct.unpack_from('<I', b, at)[0]
        at += 4
        return v

    def s():
        nonlocal at
        n = u32()
        v = b[at:at + n].decode()
        at += n
        return v

    s()
    out = {}
    for _ in range(u32()):
        pid = u32()
        out[pid] = [s() for _ in range(u32())]
    return out


def fpaths(v):
    if isinstance(v, dict) and 'path' in v:
        return [v['path']]
    if isinstance(v, list):
        return [x for i in v for x in fpaths(i)]
    return []


types, chains = collections.defaultdict(list), collections.defaultdict(set)
for e in json.load(open(f'{TR}/entities.json')):
    types[e['type']].append(e)
    for c in e['typeChain']:
        chains[c].add(e['type'])
fp = {p['prefabID']: p['fields'] for p in json.load(open(f'{TR}/fieldposes.json'))['prefabs']}
parts = ppth_parts(PPTH)
on_map = set()
for p in glob.glob(f'{ROOT}/out/regress/det-*/det-spawns.jsonl'):
    for l in open(p):
        m = re.search(r'"type":"(\w+)"', l)
        if m:
            on_map.add(m.group(1))

rows = set()
for cname in sorted(c for c, (_, p, _) in lazy.items() if re.search(r'SetActive\(|\.enabled = ', src[p])):
    _, body = cls(cname)
    ms, flds = methods(body), fields(cname)
    for mn in METHODS & set(ms):
        bodies = [(mn, ms[mn])]
        for callee in set(re.findall(r'(?<![\.\w])(\w+)\(', ms[mn])) & set(ms) - METHODS - {mn}:
            bodies.append((f'{mn}>{callee}', ms[callee]))
        for label, mb in bodies:
            for m in tog.finditer(mb):
                f = resolve(m.group(1), mb[:m.start()], flds)
                if not f or not re.search(r'GameObject|Collider|Transform', flds[f]):
                    continue
                hit = []
                for t in chains.get(cname, ()):
                    for e in types[t]:
                        paths = fpaths(fp.get(e['prefabID'], {}).get(f))
                        hit.append((t, sum(1 for pp in parts.get(e['prefabID'], []) for q in paths if pp == q or pp.startswith(q + '/'))))
                reach = ','.join(sorted({t for t, _ in hit if t in on_map}))
                rows.add((cname, label, f, flds[f], m.group(0).strip()[:90], len(hit), sum(n for _, n in hit), reach))
for r in sorted(rows, key=lambda r: (-r[6], r[0])):
    print('\t'.join(map(str, r)))
