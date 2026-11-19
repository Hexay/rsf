"""List subagent transcripts touched since a date: start | mtime | MB | id | description."""
import json, os, sys, glob, datetime as dt

D = os.path.expanduser('~/.claude/projects/-srv-agents-work-rustframework/6c225397-120f-4980-bd14-0b60e315c225/subagents')
since = dt.datetime.fromisoformat(sys.argv[1] if len(sys.argv) > 1 else '2026-11-17').timestamp()
rows = []
for m in glob.glob(D + '/agent-*.meta.json'):
    j = m[:-len('.meta.json')] + '.jsonl'
    if not os.path.exists(j):
        continue
    st = os.stat(j)
    if st.st_mtime < since:
        continue
    try:
        desc = json.load(open(m)).get('description', '')
    except Exception:
        desc = '?'
    t0 = ''
    with open(j, 'rb') as f:
        for line in f:
            try:
                t0 = json.loads(line).get('timestamp', '')
            except Exception:
                continue
            if t0:
                break
    rows.append((t0[:16], dt.datetime.fromtimestamp(st.st_mtime).strftime('%m-%d %H:%M'),
                 st.st_size // 1000000, os.path.basename(j)[6:-6], desc))
for r in sorted(rows):
    print(*r, sep=' | ')
