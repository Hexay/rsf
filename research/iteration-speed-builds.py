"""Agents' build-lock calls (locked.sh build / flock …build.lock), excluding fixgate: wall per call and
the largest 'build lock busy for N s' report (a lower bound of the queue wait, reported every 300 s)."""
import glob, json, os, re, sys, statistics as S
from datetime import datetime

D = sys.argv[1]
since = sys.argv[2]
ts = lambda s: datetime.fromisoformat(s.replace('Z', '+00:00')).timestamp()
BUILD = re.compile(r'locked\.sh build|\.build\.lock')
rows = []
for f in glob.glob(D + '/subagents/agent-*.jsonl'):
    if os.path.getmtime(f) < ts(since + 'T00:00:00Z'):
        continue
    calls, bg = {}, {}
    for line in open(f):
        try:
            o = json.loads(line)
        except ValueError:
            continue
        t = o.get('timestamp')
        if not t or t < since:
            continue
        content = (o.get('message') or {}).get('content')
        if isinstance(content, str):
            m = re.search(r'<task-id>([^<]+)</task-id>', content)
            if m and m.group(1) in bg:
                cmd, t0 = bg.pop(m.group(1))
                out = re.search(r'busy for (\d+) s', content)
                rows.append((ts(t) - ts(t0), cmd, None))
            continue
        if not isinstance(content, list):
            continue
        for c in content:
            if c.get('type') == 'tool_use' and c.get('name') == 'Bash':
                cmd = c['input'].get('command', '')
                if BUILD.search(cmd) and 'fixgate' not in cmd and 'gate ' not in cmd.split('locked.sh')[-1][:6]:
                    calls[c['id']] = (cmd, t, c['input'].get('run_in_background'))
            elif c.get('type') == 'tool_result' and c.get('tool_use_id') in calls:
                cmd, t0, isbg = calls.pop(c['tool_use_id'])
                text = json.dumps(c.get('content'))
                m = re.search(r'with ID: (\w+)', text)
                if isbg and m:
                    bg[m.group(1)] = (cmd, t0)
                else:
                    w = [int(x) for x in re.findall(r'build lock busy for (\d+) s', text)]
                    rows.append((ts(t) - ts(t0), cmd, max(w) if w else 0))
d = [r[0] for r in rows]
w = [r[2] for r in rows if r[2] is not None]
print('build-lock calls (not fixgate): n=%d  wall median %.0f s  p90 %.0f s  sum %.0f s' % (len(d), S.median(d), sorted(d)[int(len(d) * .9)], sum(d)))
print('  with a busy report (waited >= 300 s): %d; reported wait sum >= %d s' % (sum(1 for x in w if x), sum(w)))
for r in sorted(rows, reverse=True)[:6]:
    print('  %5.0f s  %s' % (r[0], r[1][:110].replace('\n', ' ')))
