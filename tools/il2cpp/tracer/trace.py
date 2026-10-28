"""trace.py [--build B] [--label L] [--every S] [--seconds N] [--series a,b] [--signals F]
[--dump-every S] : runtime trace of every shader global, command-buffer global, compute/material
parameter, light and RenderSettings value the vanilla client sets, with the setting method; plus
state dumps (docs/client/STATE-DUMP.md) on each director capture signal and every --dump-every s.
See tools/il2cpp/README.md § Runtime tracer.

Only for RustClient.exe that the user started directly (Facepunch's documented EAC-disabled
mode): refuses while Rust.exe (the EAC launcher), EasyAntiCheat or start_protected_game runs, or
when the client has an anti-cheat module loaded. Never launches the client.
"""
import argparse
import json
import re
import sys
import time
from pathlib import Path

sys.path[:0] = [str(Path(__file__).resolve().parent), str(Path(__file__).resolve().parents[1])]
import gh_env  # noqa: E402
import getters  # noqa: E402
import state_config  # noqa: E402
import state_host  # noqa: E402
import targets  # noqa: E402
from attach_guard import CLIENT, client_eac_modules, client_pid, eac_processes, take_stop  # noqa: E402
from decomp_core import MethodIndex  # noqa: E402

AGENT_ORDER = ['trace.js', 'il2cpp.js', 'objects.js', 'unity_state.js', 'dump.js', 'main.js']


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


def agent_source():
    d = Path(__file__).parent / 'agent'
    return '\n'.join((d / f).read_text(encoding='utf-8') for f in AGENT_ORDER)


def on_message(sink):
    def handle(m, _):
        p = m.get('payload')
        if isinstance(p, dict) and p.get('type') == 'state_chunk':
            sink.on_chunk(p)
        else:
            print('agent:', p if p is not None else m, flush=True)
    return handle


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--build', default='26140533')
    ap.add_argument('--label', default=time.strftime('%Y%m%d-%H%M%S'))
    ap.add_argument('--every', type=float, default=5.0, help='seconds between snapshots')
    ap.add_argument('--seconds', type=float, default=0.0, help='stop after (0 = until Ctrl-C)')
    ap.add_argument('--series', default='', help='property names to record every change of')
    ap.add_argument('--signals', default='', help='director signal.jsonl: a state dump per capture')
    ap.add_argument('--dump-every', type=float, default=0.0, help='also a state dump every S seconds')
    ap.add_argument('--dump-budget-ms', type=float, default=0.0,
                    help='main-thread ms per 16 ms window a dump may take (0 = the whole dump in one frame)')
    ap.add_argument('--runtime', choices=['qjs', 'v8'], default='qjs', help='Frida JS runtime of the agent')
    a = ap.parse_args()
    import frida

    tlist, missing = targets.resolve(a.build)
    if missing:
        print(f'trace: no icall slot for {missing}')
    gspec, unslotted, _ = getters.resolve(a.build)
    if unslotted:
        print(f'trace: getters without a wrapper (resolved by name at dump time): {unslotted}')
    out_dir = gh_env.build_dir(a.build) / 'runtime' / a.label
    out_dir.mkdir(parents=True, exist_ok=True)
    callers = Callers(a.build)
    sink = state_host.Sink(a.build, a.label, callers)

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
    script = session.create_script(agent_source(), runtime=a.runtime)
    script.on('message', on_message(sink))
    script.load()
    r = script.exports_sync.init({
        'targets': tlist, 'series': [s for s in a.series.split(',') if s], 'candidates': known_names(a.build),
        'state': {'getters': gspec, 'objects': state_config.rows(), 'global_types': state_host.global_types(a.build),
                  'budget_ms': a.dump_budget_ms}})
    if r['refused']:
        session.detach()
        refuse(f'{CLIENT} has {", ".join(r["refused"])} loaded')
    sink.exe = r.get('exe')
    print(f'trace: attached to pid {pid} (main thread {r["main_thread"]}); snapshots every {a.every}s to '
          f'{out_dir}; state dumps to {sink.dir}', flush=True)

    start, n = time.time(), 0
    next_snap = start + a.every
    triggers = state_host.Triggers(a.signals, a.dump_every, start)
    take_stop('trace')
    try:
        while not a.seconds or time.time() - start < a.seconds:
            time.sleep(0.2)
            if take_stop('trace'):
                print(f'trace: stop file seen; detaching', flush=True)
                break
            now = time.time()
            for scene in triggers.due(now):
                print(f'trace: state dump {scene} requested (#{script.exports_sync.dump(scene)})', flush=True)
            if now < next_snap:
                continue
            next_snap = now + a.every
            snap = script.exports_sync.snapshot()
            snap['wall'] = now
            write_snapshot(out_dir, n, snap, callers)
            n += 1
            print(f"trace: snapshot {n}: {len(snap['entries'])} values, {len(snap['names'])} names, "
                  f"{len(snap['pending'])} hooks pending, {snap['main_thread_pumps']} main-thread setter calls, "
                  f"{snap['dumps_pending']} state dumps pending", flush=True)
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
