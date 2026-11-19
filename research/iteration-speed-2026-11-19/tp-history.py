"""Porting throughput per day on origin/master (first-parent snapshots + every non-merge commit).

Usage: python3 tp-history.py [repo] [since] > history.md
Snapshots (each day's last first-parent commit): distinct `/// port:` tags, crates/*.rs lines,
pin-surface lines and fields, vector files, regress entries + summed ceilings, replay-allow entries.
Commits: classified by what they touch (see classify()).
"""
import collections
import re
import subprocess
import sys
import tomllib

REPO = sys.argv[1] if len(sys.argv) > 1 else '/srv/agents/work/rustframework'
SINCE = sys.argv[2] if len(sys.argv) > 2 else '2026-11-02'
TAG = re.compile(r'///\s*port:\s*([^\s(]+)')
PIN = re.compile(r'(pins?(_records)?\.rs$|^pin_|^pinned\.rs$|puppet|_ticks\.rs$)')


def git(*a, check=True):
    return subprocess.run(['git', '-C', REPO, *a], capture_output=True, text=True, check=check).stdout


def is_pin(p):
    return (p.startswith('crates/') or p.startswith('tools/replay/')) and bool(PIN.search(p.rsplit('/', 1)[-1]))


def snapshot(sha):
    tags = set()
    for line in git('grep', '-h', '/// port:', sha, '--', 'crates/*.rs', check=False).splitlines():
        m = TAG.search(line)
        if m:
            tags.add(m.group(1))
    loc = pin_loc = pin_fields = 0
    for line in git('grep', '-c', '', sha, '--', 'crates/*.rs', 'tools/replay/*.rs', check=False).splitlines():
        _, path, n = line.rsplit(':', 2) if line.count(':') >= 2 else ('', '', 0)
        n = int(n)
        if path.startswith('crates/'):
            loc += n
        if is_pin(path):
            pin_loc += n
    for line in git('grep', '-c', '-E', r'^\s*pub [a-z_0-9]+:', sha, '--', 'crates/*pins*.rs', 'crates/*pin_records.rs',
                    check=False).splitlines():
        pin_fields += int(line.rsplit(':', 1)[1])
    files = git('ls-tree', '-r', '--name-only', sha, 'data').splitlines()
    vectors = sum(1 for f in files if f.startswith('data/vectors/') and f.endswith('.jsonl'))
    reg = [f for f in files if f.startswith('data/regress/') and f.endswith('.toml')]
    ceil = 0
    for f in reg:
        try:
            e = tomllib.loads(git('show', f'{sha}:{f}')).get('expect', {})
        except tomllib.TOMLDecodeError:
            continue
        ceil += e.get('max_differ', 0) + e.get('max_state_diffs', 0) + e.get('max_unequal_probes', 0)
    allow = git('show', f'{sha}:data/replay-allow.toml', check=False).count('\n[[')
    return dict(tags=len(tags), loc=loc, pin_loc=pin_loc, pin_fields=pin_fields, vectors=vectors,
                regress=len(reg), ceil=ceil, allow=allow)


def commits():
    """Per non-merge commit: date, subject, accepts, numstat, port tags added/removed."""
    out = git('log', 'origin/master', '--no-merges', f'--since={SINCE}', '--date=short',
              '--format=@@C%x09%H%x09%cd%x09%s%x09%(trailers:key=Regress-Accept,valueonly,separator=%x1f)',
              '--numstat')
    cs = {}
    cur = None
    for line in out.splitlines():
        if line.startswith('@@C\t'):
            _, h, d, s, tr = (line.split('\t') + [''])[:5]
            cur = cs[h] = dict(day=d, subj=s, accepts=len([t for t in tr.split('\x1f') if t.strip()]),
                               paths={}, tag_add=0, tag_del=0)
        elif line.strip() and cur is not None:
            a, r, p = line.split('\t', 2)
            cur['paths'][p] = (0 if a == '-' else int(a)) + (0 if r == '-' else int(r))
    patch = subprocess.Popen(['git', '-C', REPO, 'log', 'origin/master', '--no-merges', f'--since={SINCE}',
                              '--format=@@C %H', '-p', '-U0', '--', 'crates/*.rs'],
                             stdout=subprocess.PIPE, text=True, errors='replace')
    cur = None
    for line in patch.stdout:
        if line.startswith('@@C '):
            cur = cs.get(line[4:].strip())
        elif cur is not None and '/// port:' in line:
            if line.startswith('+') and not line.startswith('+++'):
                cur['tag_add'] += 1
            elif line.startswith('-') and not line.startswith('---'):
                cur['tag_del'] += 1
    return cs


def classify(c):
    p = c['paths']
    tot = sum(p.values()) or 1
    share = lambda f: sum(v for k, v in p.items() if f(k)) / tot
    s = c['subj'].lower()
    if s.startswith('regress:') or share(lambda k: k.startswith('data/regress/')) > 0.9:
        return 'ratchet'
    crates = share(lambda k: k.startswith('crates/') and not is_pin(k))
    pins = share(is_pin)
    tools = share(lambda k: k.startswith('tools/') and not is_pin(k))
    docs = share(lambda k: k.startswith(('docs/', 'research/')) or k.endswith('.md'))
    if c['tag_add'] - c['tag_del'] >= 1 and crates >= pins:
        return 'port'
    if pins > 0.25 or (re.search(r'\bpin', s) and pins + tools > crates):
        return 'pin'
    if docs > 0.6 or 'handover' in s:
        return 'docs'
    if tools + share(lambda k: k.startswith(('data/', 'Taskfile'))) > crates:
        return 'tooling'
    return 'fix'


def main():
    fp = git('log', 'origin/master', '--first-parent', f'--since={SINCE}', '--date=short', '--format=%H %cd')
    last = {}
    for line in reversed(fp.splitlines()):
        h, d = line.split()
        last[d] = h
    cs = commits()
    kinds = ['port', 'fix', 'pin', 'ratchet', 'tooling', 'docs']
    per = collections.defaultdict(collections.Counter)
    for c in cs.values():
        k = classify(c)
        per[c['day']][k] += 1
        per[c['day']]['accepts'] += c['accepts']
        per[c['day']]['tag_net'] += c['tag_add'] - c['tag_del']
        per[c['day']]['churn'] += sum(c['paths'].values())
        per[c['day']]['pin_churn'] += sum(v for k2, v in c['paths'].items() if is_pin(k2))
    print('| day | tags | crates kLOC | pin kLOC | pin fields | vectors | regress | ceilings | allow |',
          ' | '.join(kinds), '| accepts | pin churn % |')
    print('|' + '---|' * (14 + len(kinds) - 5))
    for d in sorted(last):
        s = snapshot(last[d])
        k = per[d]
        pc = 100 * k['pin_churn'] / k['churn'] if k['churn'] else 0
        print(f"| {d[5:]} | {s['tags']} | {s['loc'] / 1000:.1f} | {s['pin_loc'] / 1000:.1f} | {s['pin_fields']} | "
              f"{s['vectors']} | {s['regress']} | {s['ceil']} | {s['allow']} | "
              + ' | '.join(str(k[x]) for x in kinds) + f" | {k['accepts']} | {pc:.0f} |")
    tot = collections.Counter()
    for k in per.values():
        tot.update(k)
    print('\ntotals:', {x: tot[x] for x in kinds + ['accepts', 'tag_net']},
          f"pin churn {100 * tot['pin_churn'] / max(tot['churn'], 1):.0f}%")


if __name__ == '__main__':
    main()
