"""Handover-chain re-reading: per line, which source/doc files each agent reads that its predecessor
already read, and what the first 25 min / pre-first-edit reads cost by class.

usage: python3 -I agents-chain.py <since ISO>
"""
import json, os, re, sys, glob, collections, datetime as dt, importlib.util
spec = importlib.util.spec_from_file_location('mine', os.path.join(os.path.dirname(os.path.abspath(__file__)), 'agents-mine.py'))
mine = importlib.util.module_from_spec(spec); spec.loader.exec_module(mine)

LINE = re.compile(r'^(NPC|Vehicles|Gatherfarm|Plugins|Events|IO|Tool)(\d+)', re.I)

def rel(p):
    p = re.sub(r'^/srv/agents/work/(rustframework|rf-[\w-]+)/', '', p)
    return re.sub(r'^/tmp/claude-\d+/[^/]+/[^/]+/scratchpad/', 'SCRATCH/', p)

def files_read(c):
    if c['name'] == 'Read': return [rel(c['inp'].get('file_path', ''))]
    if c['name'] == 'Bash':
        cmd = c['inp'].get('command', '')
        if re.search(r'(^|[;&|]\s*)(sed -n|head|grep|rg|cat|awk)\b', cmd):
            return [rel(f) for f in re.findall(r'[\w./-]+\.(?:rs|cs|md|toml)\b', cmd)]
    return []

since = dt.datetime.fromisoformat(sys.argv[1]).timestamp()
by_line = collections.defaultdict(list)
for m in sorted(glob.glob(mine.D + '/agent-*.meta.json')):
    j = m[:-10] + '.jsonl'
    if not os.path.exists(j) or os.stat(j).st_mtime < since: continue
    desc = json.load(open(m)).get('description', '')
    k = LINE.match(desc)
    if not k: continue
    calls, results, ev, recs = mine.mine(j)
    if not ev or ev[0][0] < since: continue
    by_line[k.group(1).lower()].append((int(k.group(2)), desc, calls, results, ev[0][0]))

tot_rep = tot_all = 0; early = collections.Counter(); pre = collections.Counter(); nag = 0
rows = []
for line, ags in sorted(by_line.items()):
    ags.sort()
    prev = None
    for n, desc, calls, results, t0 in ags:
        nag += 1
        order = sorted(calls.items(), key=lambda kv: kv[1]['t'])
        fe = next((c['t'] for _, c in order if c['cls'] == 'edit-src'), None)
        seen = collections.Counter(); chars = collections.Counter()
        for cid, c in order:
            r = results.get(cid)
            if not r: continue
            if c['t'] - t0 < 25 * 60: early[c['cls']] += r['n']
            if fe and c['t'] < fe: pre[c['cls']] += r['n']
            for f in files_read(c):
                if f.endswith(('.rs', '.cs', '.md')):
                    seen[f] += 1; chars[f] += r['n'] / max(1, len(files_read(c)))
        if prev is not None:
            rep = sum(v for f, v in chars.items() if f in prev and f.endswith(('.rs', '.cs')))
            allc = sum(v for f, v in chars.items() if f.endswith(('.rs', '.cs')))
            reread = sum(1 for f in seen if f in prev and f.endswith(('.rs', '.cs')))
            nsrc = sum(1 for f in seen if f.endswith(('.rs', '.cs')))
            rows.append((desc[:30], nsrc, reread, int(allc / 1000), int(rep / 1000)))
            tot_rep += rep; tot_all += allc
        prev = set(seen)
print('| agent | src files read | also read by predecessor | src chars k | of which re-read k |')
print('|---|---|---|---|---|')
for r in rows[::max(1, len(rows) // 14)]: print('| ' + ' | '.join(map(str, r)) + ' |')
print(f'\nchain re-read share of source-read chars: {100 * tot_rep / max(1, tot_all):.0f}% ({tot_rep / 1e6:.1f}M of {tot_all / 1e6:.1f}M chars, {len(rows)} successor agents)')
t = sum(early.values())
print(f'first 25 min result chars per agent: {t / nag / 1000:.0f}k;', [(k, f'{100 * v / t:.0f}%') for k, v in early.most_common(8)])
t = sum(pre.values())
print(f'pre-first-edit result chars per agent: {t / nag / 1000:.0f}k;', [(k, f'{100 * v / t:.0f}%') for k, v in pre.most_common(8)])
