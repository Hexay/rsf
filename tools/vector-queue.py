#!/usr/bin/env python3
"""The vector line's work list (docs/net/VECTOR-LINE.md): every covered census method whose vectors don't pass,
bucketed and grouped, ranked by vanilla calls in the det recordings' census replays.

Buckets:
  a  recorded vanilla calls exist (a data/vectors file, or `pre` records in a vanilla capture under out/) and the
     vector test fails, skips, is fail-unmodelled, is missing (no harness reports it) or isn't extracted: ready now
  b  a vector probe names it but no capture recorded a call, or its vectors pass clean but < MIN_PASS: recapture
  c  no vector probe names it: write one (data/vector-probes/**.toml)
Passing = porttags' `select --vectors` rule (tools/porttags/src/vectors.rs all_pass): pass >= 2, no fail,
fail-unmodelled or skip. Inputs: `porttags covered`; rsf-server status = the wave's out/vectors-baseline/<origin/master>.json
(or --server-status); the engine-free crates' vector tests (rsf-io/farm/deploy/vehicle/npc, run here unless --ef-logs);
data/vector-probes/**.toml `fn` keys (`callees`/`overrides` expansions not counted); vanilla captures = out/**/probe.jsonl
with a probe-done.json beside it (copies under nested */out/ skipped), indexed once per size+mtime in out/vecfirst/capidx/;
det calls = out/det/census/*/named.json (det-unwired.py's census replays).
usage: tools/vector-queue.py [--md research/vector-queue.md] [--tsv out/vecfirst/queue.tsv] [--server-status F]
                             [--ef-logs DIR] [--no-scan]
Run at the checkout root.
"""
import argparse, glob, hashlib, importlib.util, json, os, subprocess, sys, tomllib
from collections import Counter, defaultdict

MIN_PASS = 2
OUT = 'out/vecfirst'
# site path prefix -> group; longest match wins
GROUPS = {
    'crates/rsf-ai': 'ai', 'crates/rsf-npc': 'ai', 'crates/rsf-nav': 'ai',
    'crates/rsf-server/src/npc': 'ai', 'crates/rsf-server/src/animal': 'ai', 'crates/rsf-server/src/livestock': 'ai',
    'crates/rsf-vehicle': 'vehicles', 'crates/rsf-server/src/vehicle': 'vehicles',
    'crates/rsf-io': 'io', 'crates/rsf-server/src/io': 'io', 'crates/rsf-server/src/liquid': 'io',
    'crates/rsf-deploy': 'deployables', 'crates/rsf-server/src/deployable': 'deployables',
    'crates/rsf-server/src/autoturret': 'deployables',
    'crates/rsf-farm': 'farming', 'crates/rsf-server/src/farming': 'farming',
    'crates/rsf-server/src/building': 'building', 'crates/rsf-server/src/stability': 'building',
    'crates/rsf-server/src/privilege': 'building',
    'crates/rsf-server/src/item': 'items', 'crates/rsf-server/src/loot': 'items', 'crates/rsf-server/src/craft': 'items',
    'crates/rsf-server/src/gather': 'items', 'crates/rsf-server/src/modifiers': 'items',
    'crates/rsf-server/src/combat': 'combat', 'crates/rsf-server/src/weapons': 'combat', 'crates/rsf-server/src/guns': 'combat',
    'crates/rsf-server/src/melee': 'combat', 'crates/rsf-server/src/metabolism': 'combat', 'crates/rsf-antihack': 'combat',
    'crates/rsf-server/src/world': 'world/spawn', 'crates/rsf-server/src/spawn': 'world/spawn',
    'crates/rsf-server/src/populate': 'world/spawn', 'crates/rsf-server/src/events': 'world/spawn',
    'crates/rsf-server/src/deep_sea': 'world/spawn', 'crates/rsf-server/src/monument_blocker': 'world/spawn',
    'crates/rsf-server/src/radiation': 'world/spawn', 'crates/rsf-server/src/occlusion': 'world/spawn',
    'crates/rsf-server/src/truth': 'world/spawn', 'crates/rsf-server/src/dive_buoy': 'world/spawn', 'crates/rsf-map': 'world/spawn',
    'crates/rsf-server/src/conn': 'net', 'crates/rsf-server/src/rpc': 'net', 'crates/rsf-server/src/emit': 'net',
    'crates/rsf-server/src/server': 'net', 'crates/rsf-net': 'net', 'crates/rsf-server/src/console': 'net',
    'crates/rsf-server/src/rcon': 'net', 'crates/rsf-server/src/admin': 'net',
    'crates/rsf-server/src/clans': 'social', 'crates/rsf-server/src/teams': 'social', 'crates/rsf-server/src/users': 'social',
    'crates/rsf-server/src/notify': 'social',
    'crates/rsf-server/src/entity': 'entity core', 'crates/rsf-server/src/base': 'entity core',
    'crates/rsf-server/src/parent': 'entity core', 'crates/rsf-server/src/children': 'entity core',
    'crates/rsf-server/src/clocks': 'entity core', 'crates/rsf-server/src/persist': 'entity core',
    'crates/rsf-server/src/lifecycle': 'entity core',
    'crates/rsf-physics': 'physics/math', 'crates/rsf-physx': 'physics/math', 'crates/rsf-unity': 'physics/math',
    'crates/rsf-server/src/physics': 'physics/math',
}


def group(site):
    best = max((p for p in GROUPS if site.startswith(p)), key=len, default=None)
    return GROUPS[best] if best else 'other'


def key(name):
    return name.split('(')[0].replace('+', '.')


def sh(cmd):
    return subprocess.run(cmd, shell=True, check=True, capture_output=True, text=True).stdout


def covered():
    pt = sh('tools/porttags-build.sh').strip()
    rows = []
    for l in sh(f'{pt} covered').splitlines():
        census, tag, site, calls, systems = l.split('\t')
        rows.append(dict(census=census, tag=tag, site=site, calls=int(calls), systems=systems))
    return rows


def server_status(path):
    if not path:
        sha = sh('git rev-parse origin/master').strip()
        path = f'out/vectors-baseline/{sha}.json'
        if not os.path.exists(path):
            path = max(glob.glob('out/vectors-baseline/*.json'), key=os.path.getmtime)
            print(f'vector-queue: no baseline for origin/master {sha[:10]}, using {path}', file=sys.stderr)
    return path, json.load(open(path))


def tool(name):
    """A sibling tools/<name>.py as a module."""
    spec = importlib.util.spec_from_file_location(name.replace('-', '_'), os.path.join(os.path.dirname(__file__), f'{name}.py'))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


VS = tool('vector-status')
VT = tool('vector-triage')
EF = VS.EF


def run_ef(logdir):
    os.makedirs(logdir, exist_ok=True)
    for c in EF:
        r = subprocess.run(f'nice -n 10 cargo test -q -j 4 -p rsf-{c} --test vectors -- --nocapture > {logdir}/ef-{c}.log 2>&1',
                           shell=True)
        if r.returncode:
            print(f'vector-queue: rsf-{c} vectors rc={r.returncode} (its counts still read)', file=sys.stderr)


def vector_files():
    out = defaultdict(list)
    for p in glob.glob('data/vectors/**/*.jsonl', recursive=True):
        out[key(os.path.basename(p)[:-6])].append(os.path.dirname(p)[len('data/vectors'):].strip('/') or '.')
    return out


def probes():
    out = defaultdict(list)
    for p in sorted(glob.glob('data/vector-probes/**/*.toml', recursive=True)):
        try:
            t = tomllib.load(open(p, 'rb'))
        except Exception as e:
            print(f'vector-queue: {p}: {e}', file=sys.stderr)
            continue
        for pr in t.get('probe', []):
            if 'fn' in pr:
                out[key(pr['fn'])].append(p[len('data/vector-probes/'):-5])
    return out


def captures():
    found = []
    for root, dirs, files in os.walk('out'):
        depth = root.count('/')
        dirs[:] = [d for d in dirs if not (depth >= 1 and d == 'out') and not (root == 'out' and d in ('regress', 'decomp'))
                   and depth < 6]
        if 'probe.jsonl' in files and 'probe-done.json' in files:
            found.append(os.path.join(root, 'probe.jsonl'))
    return sorted(found)


PRE = r'^\{"t":[^,]*,"seq":[0-9]*,"fn":"([^"]*)".*"pre":\{'


def scan(path):
    """fn -> `pre` record count in one capture, cached per size+mtime."""
    st = os.stat(path)
    cache = f'{OUT}/capidx/{hashlib.sha1(path.encode()).hexdigest()[:16]}.json'
    stamp = [path, st.st_size, int(st.st_mtime)]
    if os.path.exists(cache):
        c = json.load(open(cache))
        if c['stamp'] == stamp:
            return c['pre']
    print(f'vector-queue: scanning {path} ({st.st_size >> 20} MB)', file=sys.stderr)
    r = subprocess.run(['rg', '-a', '-o', '-r', '$1', PRE, path], capture_output=True, text=True)
    pre = dict(Counter(r.stdout.split()))
    os.makedirs(os.path.dirname(cache), exist_ok=True)
    json.dump({'stamp': stamp, 'pre': pre}, open(cache, 'w'))
    return pre


def det_calls():
    out = Counter()
    srcs = sorted(glob.glob('out/det/census/*/named.json'))
    for p in srcs:
        for m in json.load(open(p))['Methods']:
            out[m['Name']] += m.get('Total', 0)
    return out, srcs


def class_of(r, tri):
    """Triage class of a queue row: its fn's in vector-triage, else by status (untested: no port invokes it)."""
    hit = [tri[n] for n in (key(r['tag']), r['census']) if n in tri]
    return hit[0] if hit else 'port' if r['status'] == 'untested' else 'capture'


def status_of(c):
    p, f, fu, s = c.get('pass', 0), c.get('fail', 0), c.get('fail_unmodelled', 0), c.get('skip', 0)
    if f or fu or s:
        return 'fail' if f else 'fail-unmodelled' if fu else 'skip', f'pass {p} fail {f} fu {fu} skip {s}'
    if p == 0:
        return 'untested', 'no harness reports it'
    return ('pass', f'pass {p}') if p >= MIN_PASS else ('thin', f'pass {p} < {MIN_PASS}')


def classify(r, st, vf, pr, caps):
    names = {key(r['tag']), r['census']}
    if r['census'].count('.') > 1:
        names.add(r['census'].split('.', r['census'].count('.') - 1)[-1])
    c = Counter()
    for n in names:
        if n in st:
            c.update(st[n])
    files = sorted({d for n in names for d in vf.get(n, [])})
    pfiles = sorted({p for n in names for p in pr.get(n, [])})
    raw = sorted({cap for cap, fns in caps.items() if any(n in fns for n in names)})
    s, detail = status_of(c) if c else (('untested', 'no harness reports it') if files else ('none', ''))
    if s == 'pass':
        return None
    if s == 'thin':
        return 'b', 'thin', detail, 'recapture for more shapes: ' + (', '.join(pfiles) or 'no probe toml')
    if files:
        return 'a', s, detail, f'vectors in {",".join(files)}'
    if raw:
        return 'a', 'extract', f'pre records in {len(raw)} capture(s)', f'rsf-vectors `vectors` on {raw[0]}'
    if pfiles:
        return 'b', 'no-calls', '', 'recapture: ' + ', '.join(pfiles)
    return 'c', 'no-probe', '', 'write a probe (replay probes-gen --vectors)'


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--md', default='research/vector-queue.md')
    ap.add_argument('--tsv', default=f'{OUT}/queue.tsv')
    ap.add_argument('--server-status')
    ap.add_argument('--ef-logs')
    ap.add_argument('--no-scan', action='store_true')
    a = ap.parse_args()
    rows = covered()
    spath, sst = server_status(a.server_status)
    logdir = a.ef_logs or f'{OUT}/ef'
    if not a.ef_logs:
        run_ef(logdir)
    st = defaultdict(Counter)
    for f, c in VS.merged(sst, logdir).items():
        st[key(f)].update(c)
    vf, pr = vector_files(), probes()
    caps = {} if a.no_scan else {p: {key(f) for f in scan(p)} for p in captures()}
    det, dsrcs = det_calls()
    tri = {key(f): c for f, c in VT.fn_classes().items()}
    q = []
    for r in rows:
        k = classify(r, st, vf, pr, caps)
        if k:
            r = dict(r, bucket=k[0], status=k[1], detail=k[2], next=k[3], group=group(r['site']), det=det.get(r['census'], 0))
            q.append(dict(r, cls=class_of(r, tri)))
    q.sort(key=lambda r: (r['group'], r['bucket'], -r['det'], -r['calls'], r['census']))
    os.makedirs(os.path.dirname(a.tsv), exist_ok=True)
    cols = ('group', 'bucket', 'cls', 'status', 'det', 'calls', 'tag', 'site', 'detail', 'next')
    with open(a.tsv, 'w') as f:
        f.write('group\tbucket\tclass\tstatus\tdet_calls\tcensus_calls\ttag\tsite\tdetail\tnext\n')
        for r in q:
            f.write('\t'.join(str(r[k]) for k in cols) + '\n')
    write_md(a.md, q, len(rows), spath, dsrcs, len(caps))
    tot = Counter(r['bucket'] for r in q)
    print(f'vector-queue: {len(rows)} covered, {len(rows) - len(q)} passing, queue {len(q)}: '
          f'a {tot["a"]}  b {tot["b"]}  c {tot["c"]} -> {a.md}, {a.tsv}')


def write_md(path, q, ncov, spath, dsrcs, ncaps):
    from collections import OrderedDict
    by = OrderedDict()
    for r in q:
        by.setdefault(r['group'], []).append(r)
    tot = Counter(r['bucket'] for r in q)
    L = ['# Vector queue', '',
         f'Generated by `tools/vector-queue.py` (its docstring: inputs, bucket rules) at '
         f'{sh("git rev-parse --short HEAD").strip()}. Loop: docs/net/VECTOR-LINE.md. '
         f'Machine-readable copy: out/vecfirst/queue.tsv. Regenerate; never hand-edit.', '',
         f'- {ncov} covered census methods; {ncov - len(q)} pass their vectors (pass ≥ {MIN_PASS}, clean); '
         f'**{len(q)} queued: a {tot["a"]} (ready now), b {tot["b"]} (recapture), c {tot["c"]} (needs a probe)**.',
         f'- rsf-server status: `{spath}`; engine-free: rsf-{"/".join(EF)} vector tests; {ncaps} vanilla captures scanned.',
         f'- det calls: census replays {", ".join(f"`{s}`" for s in dsrcs) or "(none)"}; then census calls (out/census).',
         '- Status: `fail` / `fail-unmodelled` / `skip` (vector test), `untested` (vector file, no harness ports it),'
         ' `extract` (capture has `pre` records, no data/vectors file), `thin` (clean, too few), `no-calls`, `no-probe`.',
         '- Class (tools/vector-triage.py; out/vecfirst/triage.tsv has each vector and its cause): `port` (ours wrong or'
         ' missing), `bench` (harness can\'t stage or read it), `capture` (vanilla\'s record lacks it), `design` (kept gap).'
         ' A fn takes the class of most of its non-passing vectors; b and c rows are `capture`.', '',
         '## Bucket a by class', '', '| class | fns |', '|---|---:|']
    ca = Counter(r['cls'] for r in q if r['bucket'] == 'a')
    L += [f'| {c} | {ca[c]} |' for c in VT.CLASSES]
    L += ['', '## Totals', '', '| group | a | b | c | total |', '|---|---:|---:|---:|---:|']
    for g, rs in sorted(by.items(), key=lambda kv: -len(kv[1])):
        c = Counter(r['bucket'] for r in rs)
        L.append(f'| {g} | {c["a"]} | {c["b"]} | {c["c"]} | {len(rs)} |')
    L.append(f'| **all** | {tot["a"]} | {tot["b"]} | {tot["c"]} | {len(q)} |')
    for g, rs in sorted(by.items(), key=lambda kv: -len(kv[1])):
        L += ['', f'## {g}']
        for b in 'abc':
            sub = [r for r in rs if r['bucket'] == b]
            if not sub:
                continue
            L += ['', f'### {g}: {b} ({len(sub)})', '']
            if b == 'c':
                L += ['| det calls | calls | fn | site |', '|---:|---:|---|---|']
                L += [f'| {r["det"]} | {r["calls"]} | `{r["tag"]}` | {r["site"]} |' for r in sub]
                continue
            L += ['| det calls | calls | fn | class | status | detail | site | next |', '|---:|---:|---|---|---|---|---|---|']
            L += [f'| {r["det"]} | {r["calls"]} | `{r["tag"]}` | {r["cls"]} | {r["status"]} | {r["detail"]} | {r["site"]} | {r["next"]} |'
                  for r in sub]
    open(path, 'w').write('\n'.join(L) + '\n')


if __name__ == '__main__':
    main()
