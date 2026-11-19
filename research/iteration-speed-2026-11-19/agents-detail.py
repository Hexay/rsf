"""Drill-down over line-agent transcripts (uses agents-mine.py's parser).

usage: python3 -I agents-detail.py <since ISO> <what> [agent-id ...]
what: fgtop       longest foreground calls per class (wait-poll, inspect-out), normalized
      coordidle   turns ended then woken by a coordinator message: last text before + message head
      blocks      hook blocks: tag, seconds until the next tool call, blocked command head
      monitor     Monitor calls: command head + result head
      python      inline python / jq commands: what files they read (normalized)
      envs        RSF_* switches set in commands, and whether the name appears in docs/
"""
import json, os, re, sys, glob, collections, datetime as dt
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import importlib.util
spec = importlib.util.spec_from_file_location('mine', os.path.join(os.path.dirname(os.path.abspath(__file__)), 'agents-mine.py'))
mine = importlib.util.module_from_spec(spec); spec.loader.exec_module(mine)

LINE = re.compile(r'^(NPC|Vehicles|Gatherfarm|Plugins|Events|IO|Tool)\d+', re.I)

def norm(s):
    s = re.sub(r'/tmp/claude-\d+/[^ ]*?/(tasks|scratchpad)/', r'<\1>/', s)
    s = re.sub(r'/srv/agents/work/rf-[\w-]+', 'WT', s)
    return re.sub(r'\b[0-9a-f]{7,40}\b|\b\d+\b', 'N', s)

def agents(since, want):
    t = dt.datetime.fromisoformat(since).timestamp()
    for m in sorted(glob.glob(mine.D + '/agent-*.meta.json')):
        aid = os.path.basename(m)[6:-10]; j = m[:-10] + '.jsonl'
        if not os.path.exists(j) or os.stat(j).st_mtime < t: continue
        desc = json.load(open(m)).get('description', '')
        if want and aid not in want: continue
        if not want and not LINE.match(desc): continue
        calls, results, ev, recs = mine.mine(j)
        if not ev or ev[0][0] < t: continue
        yield aid, desc, calls, results, ev

def main():
    since, what, want = sys.argv[1], sys.argv[2], set(sys.argv[3:])
    agg = collections.Counter(); aggn = collections.Counter(); ex = {}
    for aid, desc, calls, results, ev in agents(since, want):
        order = sorted(calls.items(), key=lambda kv: kv[1]['t'])
        if what == 'fgtop':
            for cid, c in order:
                r = results.get(cid)
                if c['bg'] or not r or c['cls'] not in ('wait-poll', 'inspect-out', 'bash-other'): continue
                k = (c['cls'], norm(json.dumps(c['inp'].get('command') or c['inp'])[:110]))
                agg[k] += r['t'] - c['t']; aggn[k] += 1; ex.setdefault(k, desc[:20])
        elif what == 'coordidle':
            last_text = ''
            for i, e in enumerate(ev):
                if e[1] == 'asst' and e[2]['text']: last_text = e[2]['text']
                if e[1] == 'asst' and e[2]['stop'] == 'end_turn' and i + 1 < len(ev):
                    nxt = next((x for x in ev[i + 1:] if x[1] == 'note'), None)
                    if nxt and 'coordinator' in nxt[2]['text']:
                        gap = (nxt[0] - e[0]) / 60
                        if gap > 3:
                            msg = nxt[2]['text'].split('From main:', 1)[-1][:160].replace('\n', ' ')
                            print(f'{desc[:22]} | {gap:.0f} min | LAST: {last_text[-200:]!r} | MAIN: {msg!r}')
        elif what == 'blocks':
            for n, (cid, c) in enumerate(order):
                r = results.get(cid)
                if not r: continue
                m = re.search(r'Blocked by bash-guard \[([\w-]+)\]', r['txt'])
                if not m: continue
                nt = order[n + 1][1]['t'] if n + 1 < len(order) else r['t']
                k = m.group(1); agg[k] += nt - r['t']; aggn[k] += 1
                ex.setdefault(k, []).append(norm((c['inp'].get('command') or '')[:90]))
        elif what == 'monitor':
            for cid, c in order:
                if c['name'] != 'Monitor': continue
                r = results.get(cid, {})
                k = ('ERR ' if r.get('err') else 'ok  ') + norm(json.dumps(c['inp'])[:150])
                agg[k] += 1
        elif what == 'python':
            for cid, c in order:
                cmd = c['inp'].get('command', '') if c['name'] == 'Bash' else ''
                if not re.search(mine.ADHOC['inline-python'] + '|' + mine.ADHOC['jq'], cmd): continue
                files = re.findall(r'[\w./-]+\.(?:jsonl|json|txt|log|toml|csv)', cmd)
                kinds = sorted(set(re.sub(r'.*/', '', f) for f in files)) or ['<stdin/none>']
                for f in kinds: agg[norm(f)] += 1
                aggn[aid] += 1
        elif what == 'envs':
            for cid, c in order:
                for e in set(re.findall(r'\b(RSF_[A-Z0-9_]+)=', c['inp'].get('command', '') if c['name'] == 'Bash' else '')):
                    agg[e] += 1; ex.setdefault(e, set()).add(desc.split(':')[0])
    if what == 'fgtop':
        for k, v in sorted(agg.items(), key=lambda kv: -kv[1])[:30]:
            print(f'{v / 60:6.0f} min {aggn[k]:4d}x {k[0]:11s} [{ex[k]}] {k[1]}')
    elif what == 'blocks':
        for k, v in agg.most_common():
            print(f'{k}: {aggn[k]} blocks, {v / 60:.0f} min to next call, mean {v / aggn[k]:.0f} s')
            for s, n in collections.Counter(ex[k]).most_common(4): print('    ', n, s)
    elif what == 'monitor':
        for k, v in agg.most_common(25): print(v, k)
    elif what == 'python':
        print('agents using inline python/jq:', len(aggn), 'calls:', sum(aggn.values()))
        for k, v in agg.most_common(30): print(v, k)
    elif what == 'envs':
        docs = open('/dev/null').read()
        import subprocess
        for k, v in agg.most_common(40):
            hit = subprocess.run(['grep', '-rlqw', k, '/srv/agents/work/rustframework/docs'], capture_output=True).returncode == 0
            print(f'{v:4d} {k:28s} documented={hit} {sorted(ex[k])[:4]}')

if __name__ == '__main__':
    main()
