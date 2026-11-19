"""Where an agent's context goes: system start, tool results, own output (thinking vs visible).

usage: python3 -I agents-ctx.py <agent-id> ...
Per message id the last usage record counts. Prints k tokens.
"""
import json, os, sys, glob

D = os.path.expanduser('~/.claude/projects/-srv-agents-work-rustframework/6c225397-120f-4980-bd14-0b60e315c225/subagents')
print('| agent | start ctx | final ctx | tool-result chars/4 | output tok | of which thinking | text+tool_use tok | compactions |')
print('|---|---|---|---|---|---|---|---|')
for aid in sys.argv[1:]:
    f = D + f'/agent-{aid}.jsonl'
    desc = json.load(open(f[:-6] + '.meta.json')).get('description', '')
    use = {}; res = 0; ctxs = []; compact = 0
    for line in open(f):
        r = json.loads(line)
        if r.get('type') == 'assistant':
            m = r['message']; u = m.get('usage') or {}
            use[m.get('id')] = u
            c = u.get('input_tokens', 0) + u.get('cache_read_input_tokens', 0) + u.get('cache_creation_input_tokens', 0)
            if c: ctxs.append(c)
        elif r.get('type') == 'user' and isinstance(r['message'].get('content'), list):
            for c in r['message']['content']:
                if c.get('type') == 'tool_result':
                    t = c.get('content')
                    res += len(t) if isinstance(t, str) else sum(len(x.get('text', '')) for x in t or [] if isinstance(x, dict))
        if r.get('type') == 'system' and 'compact' in json.dumps(r)[:400]: compact += 1
    out = sum(u.get('output_tokens', 0) for u in use.values())
    th = sum((u.get('output_tokens_details') or {}).get('thinking_tokens', 0) for u in use.values())
    drops = sum(1 for a, b in zip(ctxs, ctxs[1:]) if b < a - 30000)
    print(f'| {desc[:30]} | {ctxs[0] // 1000} | {ctxs[-1] // 1000} | {res // 4000} | {out // 1000} | {th // 1000} | {(out - th) // 1000} | {compact}/{drops} |')
