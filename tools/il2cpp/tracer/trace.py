"""trace.py [--build B] [--label L] [--every S] [--seconds N] [--series a,b] : runtime trace of every
shader global, command-buffer global, compute/material parameter, light and RenderSettings value
the vanilla client sets, with the setting method. See tools/il2cpp/README.md § Runtime tracer.

Only for RustClient.exe that the user started directly (Facepunch's documented EAC-disabled
mode): refuses while Rust.exe (the EAC launcher), EasyAntiCheat or start_protected_game runs, or
when the client has an anti-cheat module loaded. Never launches the client.
"""
import argparse
import csv
import io
import json
import re
import subprocess
import sys
import time
from pathlib import Path

sys.path[:0] = [str(Path(__file__).resolve().parent), str(Path(__file__).resolve().parents[1])]
import gh_env  # noqa: E402
import targets  # noqa: E402
from decomp_core import MethodIndex  # noqa: E402

CLIENT = 'RustClient.exe'
EAC = re.compile(r'easyanticheat|start_protected_game|^rust\.exe$|anticheat', re.I)


def tasklist(*args):
    out = subprocess.run(['tasklist', '/fo', 'csv', '/nh', *args], capture_output=True, text=True).stdout
    return [row for row in csv.reader(io.StringIO(out)) if len(row) > 1]


def eac_processes():
    return sorted({r[0] for r in tasklist() if EAC.search(r[0])})


def client_pid():
    rows = tasklist('/fi', f'imagename eq {CLIENT}')
    return int(rows[0][1]) if rows else None


def client_eac_modules(pid):
    rows = tasklist('/m', '/fi', f'pid eq {pid}')
    mods = ','.join(r[2] for r in rows if len(r) > 2)
    return [m for m in mods.split(',') if 'anticheat' in m.lower()]


def known_names(build):
    """Property names earlier traces saw: the agent looks them up when it attaches after the
    client registered them."""
    names = set()
    for p in (gh_env.build_dir(build) / 'runtime').glob('*/latest.json'):
        names.update(json.loads(p.read_text(encoding='utf-8'))['names'].values())
    return sorted(n for n in names if n)


def refuse(why):
    sys.exit(f'trace: refusing: {why}. Start {CLIENT} directly (the EAC-disabled launch, as for '
             'RenderDoc), never through Steam/Rust.exe.')


class Callers:
    """'GameAssembly.dll+0x..' -> the owning method (inspector tables + .pdata extents)."""

    def __init__(self, build):
        self.index = MethodIndex(build)
        self.base = 0x180000000

    def __call__(self, at):
        m = re.fullmatch(r'GameAssembly\.dll\+0x([0-9a-f]+)', at)
        if not m:
            return at
        va = self.base + int(m.group(1), 16)
        ext = self.index.extent(va)
        owner = self.index.by_va.get(ext[0], f'{ext[0]:#x}') if ext else '?'
        return f'{owner} @ {va:#x}'


def write_snapshot(out_dir, n, snap, callers):
    for e in snap['entries']:
        e['callers'] = [callers(c) for c in e['callers']]
        e['backtrace'] = [callers(c) for c in e['backtrace']]
    (out_dir / f'snapshot-{n:04d}.json').write_text(json.dumps(snap), encoding='utf-8')
    (out_dir / 'latest.json').write_text(json.dumps(snap, indent=1), encoding='utf-8')
    rows = sorted(snap['entries'], key=lambda e: (e['kind'], str(e['name']), str(e['self'])))
    with open(out_dir / 'latest.tsv', 'w', encoding='utf-8') as f:
        f.write('kind\tname\tself\tvalue\tcount\tcaller\n')
        for e in rows:
            f.write(f"{e['kind']}\t{e['name'] or '#' + str(e['id'])}\t{e['self'] or ''}\t"
                    f"{json.dumps(e['value'])}\t{e['count']}\t{e['callers'][0] if e['callers'] else ''}\n")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--build', default='26140533')
    ap.add_argument('--label', default=time.strftime('%Y%m%d-%H%M%S'))
    ap.add_argument('--every', type=float, default=5.0, help='seconds between snapshots')
    ap.add_argument('--seconds', type=float, default=0.0, help='stop after (0 = until Ctrl-C)')
    ap.add_argument('--series', default='', help='property names to record every change of')
    a = ap.parse_args()
    import frida

    tlist, missing = targets.resolve(a.build)
    if missing:
        print(f'trace: no icall slot for {missing}')
    out_dir = gh_env.build_dir(a.build) / 'runtime' / a.label
    out_dir.mkdir(parents=True, exist_ok=True)
    callers = Callers(a.build)

    print(f'trace: waiting for {CLIENT} (start it directly, not through Steam)...', flush=True)
    while (pid := client_pid()) is None:
        if bad := eac_processes():
            refuse(f'{", ".join(bad)} running')
        time.sleep(0.1)
    if bad := eac_processes():
        refuse(f'{", ".join(bad)} running')
    if bad := client_eac_modules(pid):
        refuse(f'{CLIENT} has {", ".join(bad)} loaded')

    session = frida.attach(pid)
    script = session.create_script((Path(__file__).parent / 'agent.js').read_text(encoding='utf-8'))
    script.on('message', lambda m, _: print('agent:', m.get('payload', m), flush=True))
    script.load()
    r = script.exports_sync.init({'targets': tlist, 'series': [s for s in a.series.split(',') if s],
                                  'candidates': known_names(a.build)})
    if r['refused']:
        session.detach()
        refuse(f'{CLIENT} has {", ".join(r["refused"])} loaded')
    print(f'trace: attached to pid {pid}; snapshots every {a.every}s to {out_dir}', flush=True)

    start, n = time.time(), 0
    try:
        while not a.seconds or time.time() - start < a.seconds:
            time.sleep(a.every)
            snap = script.exports_sync.snapshot()
            snap['wall'] = time.time()
            write_snapshot(out_dir, n, snap, callers)
            n += 1
            print(f"trace: snapshot {n}: {len(snap['entries'])} values, {len(snap['names'])} names, "
                  f"{len(snap['pending'])} hooks pending", flush=True)
    except (KeyboardInterrupt, frida.InvalidOperationError):
        pass
    finally:
        try:
            session.detach()
        except frida.InvalidOperationError:
            pass
    print(f'trace: done; {out_dir / "latest.tsv"}')


if __name__ == '__main__':
    main()
