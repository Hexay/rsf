"""Coordinator merge jobs from the session transcript: merge-verify.sh / merge-wave.sh launches and
the time until their result (background completion notification or foreground result)."""
import json, re, sys, statistics as S
from datetime import datetime

P = sys.argv[1]
since = sys.argv[2] if len(sys.argv) > 2 else '2026-11-05'
ts = lambda s: datetime.fromisoformat(s.replace('Z', '+00:00')).timestamp()
launch = {}
bg = {}
rows = []
for line in open(P):
    try:
        o = json.loads(line)
    except ValueError:
        continue
    t = o.get('timestamp')
    if not t or t < since or o.get('isSidechain'):
        continue
    msg = o.get('message') or {}
    content = msg.get('content') if isinstance(msg, dict) else None
    if not isinstance(content, list):
        if isinstance(content, str) and '<task-notification>' in content:
            m = re.search(r'<task-id>([^<]+)</task-id>', content)
            if m and m.group(1) in bg:
                cmd, t0 = bg.pop(m.group(1))
                rows.append((t0, ts(t) - ts(t0), cmd))
        continue
    for c in content:
        if c.get('type') == 'tool_use' and c.get('name') == 'Bash':
            cmd = c['input'].get('command', '')
            if re.search(r'merge-verify\.sh|merge-wave\.sh', cmd):
                launch[c['id']] = (cmd, t, c['input'].get('run_in_background'))
        elif c.get('type') == 'tool_result' and c.get('tool_use_id') in launch:
            cmd, t0, isbg = launch.pop(c['tool_use_id'])
            text = json.dumps(c.get('content'))
            m = re.search(r'with ID: (\w+)', text)
            if isbg and m:
                bg[m.group(1)] = (cmd, t0)
            else:
                rows.append((t0, ts(t) - ts(t0), cmd))
for t0, d, cmd in sorted(rows):
    b = re.findall(r'merge-(?:verify|wave)\.sh\s+([^;&|>]*)', cmd)
    print('%s %6.0fs  %s' % (t0[:16], d, ' | '.join(x.strip()[:70] for x in b)))
d = [r[1] for r in rows]
if d:
    print('n=%d median %.0fs sum %.0fs' % (len(d), S.median(d), sum(d)))
