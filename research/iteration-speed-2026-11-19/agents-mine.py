"""Per-agent wall-time timeline + tool/pattern counts from subagent transcripts.

usage: python3 -I agents-mine.py <since ISO> <out.json> [agent-id ...]
Each gap between consecutive transcript records is charged to one class:
  fg:<cls>    a foreground tool call was outstanding (earliest-started one wins)
  idle:<cls>  the agent had ended its turn; <cls> = class of the bg job whose notification woke it
  model:<cls> the model was generating; <cls> = class of the next tool call it made
"""
import json, os, re, sys, glob, collections, datetime as dt

D = os.path.expanduser('~/.claude/projects/-srv-agents-work-rustframework/6c225397-120f-4980-bd14-0b60e315c225/subagents')

DIAG_TOOLS = {
    'firstdiv': r'\bfirstdiv\b', 'statediff-watch': r'statediff[^|;]*--watch', 'statediff-ab': r'statediff[^|;]*--ab\b',
    'statediff': r'\bstatediff\b', 'replay-probes': r'replay[^|;]* probes\b', 'replay-watch': r'replay[^|;]* watch\b',
    'rsf.trace': r'rsf\.trace|RSF_REGRESS_SERVER', 'RSF_WATCH': r'RSF_WATCH|rsf\.watch', 'oracle': r'\boracle\b',
    'wave-attrib': r'wave-attrib', 'replay-at': r'replay-at\.sh', 'retry.sh': r'retry\.sh', 'checkpoint': r'regress[^|;]* checkpoint|@k\b|--at-firstdiv',
    'randdiff': r'\brranddiff\b|\brandd?iff\b', 'spawndiff': r'\bspawndiff\b', 'joins': r'replay[^|;]* joins\b',
    'regress-bisect': r'regress-bisect', 'probes-when/stack': r'\bwhen\s*=|\bstack\s*=|\bcallees\s*=|\bwithin\s*=',
}
ADHOC = {
    'inline-python': r'python3?\s+(-I\s+)?-c|python3?\s+(-I\s+)?-\s*<<|python3?\s+-I?\s*<<',
    'python-on-json': r'python3?[^|]*(\.jsonl|report\.json|probe|watch\.jsonl|trace\.jsonl)',
    'jq': r'(^|[|;&]\s*)jq\b',
    'grep-jsonl': r'(grep|rg)[^|;]*\.jsonl',
}

def classify_bash(c):
    s = c
    if re.search(r'tail --pid|(^|[;&]\s*)sleep \d|\b(until|while)\b[\s\S]*\bsleep\s+[\d$]|inotifywait|wait\.sh', s) or \
            re.search(r'timeout \d+', s) and re.search(r'tail\b[^|;]*\s-(\w*[fF]|n ?\+?\d+ -[fF])\b', s):
        return 'wait-poll'
    if re.search(r'merge-wave', s): return 'merge'
    if re.search(r'locked\.sh build|cargo (build|test|clippy|check)', s) and not re.search(r'regress[^|;]* run|retry\.sh', s):
        return 'build'
    if re.search(r'\bfirstdiv\b|statediff|replay[^|;]* (probes|watch|joins|randdiff|spawndiff)\b|\brandd?iff\b|spawndiff', s):
        return 'diag-tool'
    if re.search(r'regress[^|;]* (run|checkpoint|compare|pin|accept)|retry\.sh|regress-bisect|wave-attrib|task replay|task regress', s):
        return 'regress'
    if re.search(r'repro[: ](up|run|down)|botfarm[^|;]*repro|locked\.sh vanilla|truth-run|oracle-run|oracle:run|task truth|capture\.sh|RustDedicated|map-scan|botfarm[^|;]* run', s):
        return 'vanilla'
    if re.search(r'cargo (build|test|clippy|check|run|nextest)|locked\.sh build|fixgate|gate\.sh|task (gate|test|lint|vectors)|porttags', s):
        return 'build'
    if re.search(r'replay-at\.sh|target/[a-z]+/replay |/replay (run|window)|world\.sh|trace\.sh|task (world|scenario)|soak|verify\.sh', s):
        return 'replay-run'
    for k, p in ADHOC.items():
        if re.search(p, s): return 'adhoc-script'
    if re.search(r'(^|[;&|]\s*)(git)( -C \S+)? (worktree|fetch|checkout|switch|merge|reset|clone|branch)', s): return 'git-setup'
    if re.search(r'(^|[;&|]\s*)git( -C \S+)? (commit|push|add)', s): return 'git-commit'
    if re.search(r'(^|[;&|]\s*)git', s): return 'git-read'
    if re.search(r'rsre|out/decomp|il2cpp', s): return 'decomp'
    if re.search(r'(^|[;&|]\s*)(ps|kill|free|df|cat /sys|systemctl)\b', s): return 'proc/sys'
    if re.search(r'\.md\b', s) and re.search(r'(grep|sed -n|head|cat|awk)', s): return 'docs-read'
    if re.search(r'(^|[;&|]\s*)(grep|rg|sed|head|tail|cat|awk|wc|ls|cut|sort|find|diff|cmp|stat|du|file|readlink)\b', s):
        return 'inspect-out' if re.search(r'out/|tasks/|scratchpad|\.log|\.txt|\.json', s) else 'code-read'
    return 'bash-other'

def classify_path_read(p):
    if re.search(r'\.md$', p): return 'docs-read'
    if re.search(r'out/decomp|/decomp/', p): return 'decomp'
    if re.search(r'/out/|/tasks/|tool-results|scratchpad|\.log$|\.txt$|\.jsonl?$', p): return 'inspect-out'
    return 'code-read'

def classify_write(p):
    if re.search(r'\.md$', p): return 'handover-write'
    if re.search(r'scratchpad|/tmp/', p): return 'scratch-write'
    return 'edit-src'

def classify(name, inp):
    if name == 'Bash': return classify_bash(inp.get('command', ''))
    if name == 'Read': return classify_path_read(inp.get('file_path', ''))
    if name in ('Edit', 'Write', 'MultiEdit', 'NotebookEdit'): return classify_write(inp.get('file_path', ''))
    if name in ('Grep', 'Glob'):
        return 'docs-read' if re.search(r'\.md', json.dumps(inp)) else ('inspect-out' if 'out/' in json.dumps(inp) else 'code-read')
    if name in ('Monitor', 'TaskOutput'): return 'wait-poll'
    if name == 'SendMessage': return 'comms'
    return 'tool-other'

def ts(r):
    t = r.get('timestamp')
    return dt.datetime.fromisoformat(t.replace('Z', '+00:00')).timestamp() if t else None

def text_of(c):
    t = c.get('content')
    if isinstance(t, list):
        t = ''.join(x.get('text', '') for x in t if isinstance(x, dict))
    return t or ''

def mine(path):
    recs = []
    with open(path) as f:
        for line in f:
            try: r = json.loads(line)
            except Exception: continue
            if r.get('type') in ('assistant', 'user') and r.get('timestamp'):
                recs.append(r)
    calls, results, notes = {}, {}, []
    ev = []  # (t, kind, data)
    for r in recs:
        t = ts(r); m = r['message']; cont = m.get('content')
        if r['type'] == 'assistant':
            u = m.get('usage') or {}
            ctx = u.get('input_tokens', 0) + u.get('cache_read_input_tokens', 0) + u.get('cache_creation_input_tokens', 0)
            for c in cont or []:
                if c.get('type') == 'tool_use':
                    calls[c['id']] = dict(t=t, name=c['name'], inp=c.get('input') or {}, cls=classify(c['name'], c.get('input') or {}),
                                         bg=bool((c.get('input') or {}).get('run_in_background')), ctx=ctx)
                    ev.append((t, 'use', c['id']))
            ev.append((t, 'asst', dict(stop=m.get('stop_reason'), ctx=ctx, text=''.join(c.get('text', '') for c in cont or [] if c.get('type') == 'text'))))
        else:
            if isinstance(cont, str):
                k = re.search(r'<tool-use-id>(\S+?)</tool-use-id>', cont)
                ev.append((t, 'note', dict(tid=k.group(1) if k else None, text=cont)))
            else:
                for c in cont or []:
                    if c.get('type') == 'tool_result':
                        txt = text_of(c)
                        results[c['tool_use_id']] = dict(t=t, n=len(txt), err=bool(c.get('is_error')), txt=txt[:600], full=txt if len(txt) < 4000 else txt[:4000])
                        ev.append((t, 'res', c['tool_use_id']))
                    elif c.get('type') == 'text':
                        ev.append((t, 'note', dict(tid=None, text=c.get('text', ''))))
    ev.sort(key=lambda e: e[0])
    return calls, results, ev, recs

def timeline(calls, results, ev):
    out = collections.Counter()
    outstanding = {}
    bgout = {}
    ended = False
    for i in range(len(ev) - 1):
        t, kind, d = ev[i]
        if kind == 'use':
            c = calls[d]
            if not c['bg'] and d in results: outstanding[d] = c['t']
            if c['bg']: bgout[d] = c['t']
            ended = False
        elif kind == 'res':
            outstanding.pop(d, None)
        elif kind == 'asst':
            ended = d['stop'] == 'end_turn'
        elif kind == 'note':
            ended = False
            bgout.pop(d['tid'], None)
            if 'session restarted' in d['text']: bgout.clear()
        gap = ev[i + 1][0] - t
        if gap <= 0: continue
        if outstanding:
            cid = min(outstanding, key=outstanding.get)
            if calls[cid]['cls'] == 'wait-poll' and bgout:
                out['fgpoll:' + calls[max(bgout, key=bgout.get)]['cls']] += gap
            else:
                out['fg:' + calls[cid]['cls']] += gap
        elif ended:
            nxt = next((e for e in ev[i + 1:] if e[1] == 'note'), None)
            if nxt and nxt[2]['tid'] in calls: out['idle:' + calls[nxt[2]['tid']]['cls']] += gap
            elif bgout and t - max(bgout.values()) < 4 * 3600:
                out['idle:' + calls[max(bgout, key=bgout.get)]['cls']] += gap
            elif nxt and 'coordinator' in nxt[2]['text']: out['idle:await-main'] += gap
            else: out['idle:other'] += gap
        else:
            nxt = next((e for e in ev[i + 1:] if e[1] == 'use'), None)
            out['model:' + (calls[nxt[2]]['cls'] if nxt else 'final')] += gap
    return out

def analyse(path):
    calls, results, ev, recs = mine(path)
    if not ev: return None
    t0, t1 = ev[0][0], ev[-1][0]
    tl = timeline(calls, results, ev)
    order = sorted(calls.items(), key=lambda kv: kv[1]['t'])
    first_edit = next((c for _, c in order if c['cls'] == 'edit-src'), None)
    pre = collections.Counter()
    for _, c in order:
        if first_edit and c['t'] >= first_edit['t']: break
        pre[c['cls']] += 1
    doc_chars = collections.Counter(); doc_chars_pre = 0; doc_reads = []
    for cid, c in order:
        if c['cls'] == 'docs-read' and cid in results:
            n = results[cid]['n']
            p = c['inp'].get('file_path') or c['inp'].get('command', '')[:80]
            doc_chars[os.path.basename(c['inp'].get('file_path', 'grep/sed'))] += n
            if not first_edit or c['t'] < first_edit['t']: doc_chars_pre += n
    tools = collections.Counter(); adhoc = collections.Counter(); envs = collections.Counter()
    blocks = collections.Counter(); mon_err = []; errs = 0; tracing = 0; reverts = 0
    bgjobs = collections.Counter(); bgdur = collections.Counter()
    notes_by_tid = {e[2]['tid']: e[0] for e in ev if e[1] == 'note' and e[2]['tid']}
    for cid, c in order:
        s = json.dumps(c['inp'])
        for k, p in DIAG_TOOLS.items():
            if re.search(p, s): tools[k] += 1
        if c['name'] == 'Bash':
            cmd = c['inp'].get('command', '')
            for k, p in ADHOC.items():
                if re.search(p, cmd): adhoc[k] += 1
            for e in set(re.findall(r'\b(RSF_[A-Z0-9_]+)=', cmd)): envs[e] += 1
            if re.search(r'git[^|;]*(checkout|restore) (--|-- )?\S*\.rs|git stash', cmd): reverts += 1
        if c['cls'] == 'edit-src' and re.search(r'eprintln!|println!|dbg!|RSF_DBG|RSF_DEBUG', c['inp'].get('new_string', '') + c['inp'].get('content', '')[:0]):
            tracing += 1
        r = results.get(cid)
        if r:
            if r['err']: errs += 1
            for b in re.findall(r'Blocked by bash-guard \[([\w-]+)\]', r['txt']): blocks[b] += 1
            if 'Permission' in r['txt'][:200] and r['err']: blocks['permission'] += 1
            if c['name'] == 'Monitor' and r['err']: mon_err.append(r['txt'][:160])
        if c['bg'] and cid in notes_by_tid:
            bgjobs[c['cls']] += 1; bgdur[c['cls']] += notes_by_tid[cid] - c['t']
    res_chars = collections.Counter(); poll_ctx = 0; npoll = 0
    for cid, c in order:
        if cid in results: res_chars[c['cls']] += results[cid]['n']
        if c['cls'] == 'wait-poll' or (c['cls'] == 'inspect-out' and re.search(r'timeout \d+ .*tail -[nfF]', c['inp'].get('command', ''))):
            poll_ctx += c['ctx']; npoll += 1
    ctxs = [e[2]['ctx'] for e in ev if e[1] == 'asst' and e[2]['ctx']]
    prompt = next((r['message']['content'] for r in recs if r['type'] == 'user' and isinstance(r['message']['content'], str)), '')
    return dict(
        wall_h=(t1 - t0) / 3600, start=dt.datetime.fromtimestamp(t0).strftime('%m-%d %H:%M'),
        timeline={k: round(v / 60, 1) for k, v in tl.most_common()},
        first_edit_min=round((first_edit['t'] - t0) / 60, 1) if first_edit else None,
        ctx_at_first_edit=first_edit['ctx'] if first_edit else None, max_ctx=max(ctxs) if ctxs else 0,
        ctx_first=ctxs[0] if ctxs else 0, pre_edit_calls=dict(pre), doc_chars_pre=doc_chars_pre,
        doc_chars=dict(doc_chars.most_common(8)), tools=dict(tools), adhoc=dict(adhoc), envs=dict(envs),
        blocks=dict(blocks), mon_err=mon_err, errs=errs, ncalls=len(calls), tracing_edits=tracing, reverts=reverts,
        bgjobs=dict(bgjobs), bgdur_min={k: round(v / 60, 1) for k, v in bgdur.items()}, prompt_chars=len(prompt),
        edits=sum(1 for _, c in order if c['cls'] == 'edit-src'),
        res_chars=dict(res_chars), poll_ctx=poll_ctx, npoll=npoll,
        first_edit_file=first_edit['inp'].get('file_path', '')[-60:] if first_edit else None)

def main():
    since = dt.datetime.fromisoformat(sys.argv[1]).timestamp()
    want = set(sys.argv[3:])
    res = {}
    for m in sorted(glob.glob(D + '/agent-*.meta.json')):
        aid = os.path.basename(m)[6:-10]
        j = m[:-10] + '.jsonl'
        if not os.path.exists(j) or os.stat(j).st_mtime < since: continue
        if want and aid not in want: continue
        a = analyse(j)
        if not a: continue
        a['desc'] = json.load(open(m)).get('description', '')
        res[aid] = a
        print(aid, a['desc'], round(a['wall_h'], 2), file=sys.stderr)
    json.dump(res, open(sys.argv[2], 'w'), indent=1)

if __name__ == '__main__':
    main()
