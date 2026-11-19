"""Summarise agents-mine.py output: phase table for a sample + aggregates over line agents.

usage: python3 -I agents-report.py <all.json> [since MM-DD HH:MM]
"""
import json, re, sys, collections

GROUPS = {
    'port': ('edit-src', 'code-read', 'decomp'),
    'docs': ('docs-read',),
    'build': ('build',),
    'regress': ('regress', 'replay-run'),
    'vanilla': ('vanilla',),
    'diag': ('diag-tool', 'inspect-out', 'adhoc-script', 'scratch-write'),
    'poll': ('wait-poll',),
    'handover': ('handover-write', 'git-commit', 'comms'),
    'await-main': ('await-main',),
    'git/other': ('git-setup', 'git-read', 'merge', 'proc/sys', 'bash-other', 'tool-other', 'final', 'coord-msg', 'other'),
}
LINE = re.compile(r'^(NPC|Vehicles|Gatherfarm|Plugins|Events|IO|Tool)\d+', re.I)
SAMPLE = ['NPC45', 'NPC49', 'NPC53', 'Vehicles42', 'Vehicles44', 'Vehicles46', 'Gatherfarm24', 'Gatherfarm27',
          'Gatherfarm29', 'Plugins42', 'Events41', 'IO30', 'IO11', 'Tool10']

def group_of(cls):
    for g, cs in GROUPS.items():
        if cls in cs: return g
    return 'git/other'

def phases(a):
    g = collections.Counter(); idle = collections.Counter()
    for k, v in a['timeline'].items():
        kind, cls = k.split(':', 1)
        g[group_of(cls)] += v
        if kind in ('idle', 'fgpoll'): idle[group_of(cls)] += v
    return g, idle

def main():
    d = json.load(open(sys.argv[1]))
    since = sys.argv[2] if len(sys.argv) > 2 else '11-18 00:00'
    lines = {k: a for k, a in d.items() if LINE.match(a['desc']) and a['start'] >= since}
    print(f'line agents since {since}: {len(lines)}, wall {sum(a["wall_h"] for a in lines.values()):.1f} h')
    cols = list(GROUPS)
    print('| agent | id | wall min | ' + ' | '.join(cols) + ' | idle % | 1st edit min | ctx@1st edit k | max ctx k | edits |')
    print('|' + '---|' * (len(cols) + 8))
    tot = collections.Counter(); totidle = collections.Counter(); wall = 0
    for aid, a in sorted(lines.items(), key=lambda kv: kv[1]['start']):
        g, idle = phases(a)
        tot.update(g); totidle.update(idle); wall += a['wall_h'] * 60
        name = a['desc'].split(':')[0]
        if name in SAMPLE:
            w = a['wall_h'] * 60
            print(f"| {a['desc'][:34]} | {aid[:7]} | {w:.0f} | " + ' | '.join(f"{100 * g[c] / w:.0f}%" for c in cols)
                  + f" | {100 * sum(idle.values()) / w:.0f}% | {a['first_edit_min']} | {(a['ctx_at_first_edit'] or 0) // 1000} | {a['max_ctx'] // 1000} | {a['edits']} |")
    print(f"| **all {len(lines)} line agents** | | {wall:.0f} | " + ' | '.join(f"{100 * tot[c] / wall:.0f}%" for c in cols)
          + f" | {100 * sum(totidle.values()) / wall:.0f}% | | | | |")
    print('\nidle by cause (all line agents, h):', {k: round(v / 60, 1) for k, v in totidle.most_common()})
    print('time by group (h):', {k: round(v / 60, 1) for k, v in tot.most_common()})
    fe = sorted(a['first_edit_min'] for a in lines.values() if a['first_edit_min'] is not None)
    ce = sorted(a['ctx_at_first_edit'] for a in lines.values() if a['ctx_at_first_edit'])
    c0 = sorted(a['ctx_first'] for a in lines.values())
    dp = sorted(a['doc_chars_pre'] for a in lines.values())
    mx = sorted(a['max_ctx'] for a in lines.values())
    med = lambda x: x[len(x) // 2] if x else None
    print(f'first src edit min: median {med(fe)}, p25 {fe[len(fe)//4]}, p75 {fe[3*len(fe)//4]}; none: {sum(1 for a in lines.values() if a["first_edit_min"] is None)}')
    print(f'ctx first {med(c0)}, ctx at first edit median {med(ce)} p75 {ce[3*len(ce)//4]}; max ctx median {med(mx)}; doc chars pre-edit median {med(dp)} p75 {dp[3*len(dp)//4]} max {dp[-1]}')
    pre = collections.Counter()
    for a in lines.values(): pre.update(a['pre_edit_calls'])
    print('pre-edit calls (sum):', dict(pre.most_common()))
    docs = collections.Counter(); docn = collections.Counter()
    for a in lines.values():
        for k, v in a['doc_chars'].items(): docs[k] += v; docn[k] += 1
    print('doc chars by file (sum over agents, agents reading):', [(k, v, docn[k]) for k, v in docs.most_common(15)])
    for key in ('tools', 'adhoc', 'envs', 'blocks', 'bgjobs'):
        c = collections.Counter(); n = collections.Counter()
        for a in lines.values():
            for k, v in a[key].items(): c[k] += v; n[k] += 1
        print(f'{key}: ', [(k, v, n[k]) for k, v in c.most_common(30)])
    bd = collections.Counter(); bn = collections.Counter()
    for a in lines.values():
        for k, v in a['bgdur_min'].items(): bd[k] += v
        for k, v in a['bgjobs'].items(): bn[k] += v
    print('bg job minutes (sum, mean):', [(k, round(v), round(v / bn[k], 1)) for k, v in bd.most_common()])
    print('tracing edits (eprintln/dbg in src):', sum(a['tracing_edits'] for a in lines.values()),
          'agents:', sum(1 for a in lines.values() if a['tracing_edits']), '; git checkout/stash of .rs:', sum(a['reverts'] for a in lines.values()))
    me = collections.Counter()
    for a in d.values():
        for e in a['mon_err']: me[re.sub(r'\d+', 'N', e[:110])] += 1
    print('Monitor errors (all agents since 11-17):', me.most_common(8))
    print('prompt chars median:', med(sorted(a['prompt_chars'] for a in lines.values())))

if __name__ == '__main__':
    main()
