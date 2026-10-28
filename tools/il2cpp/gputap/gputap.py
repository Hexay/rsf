"""gputap.py [--build B] [--label L] [--signals signal.jsonl] [--arm] [--decode] : records every
draw/dispatch of one armed frame of the vanilla client (bound shaders by bytecode, constant-buffer
bytes, SRVs, targets, state) per director `capture` signal or per Enter (--arm). See README.md.

Only for RustClient.exe that the user started directly (the EAC-disabled launch); see ../attach_guard.py.
Never launches the client.
"""
import argparse
import json
import os
import subprocess
import sys
import threading
import time
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
sys.path[:0] = [str(HERE), str(HERE.parent)]
import attach_guard as guard  # noqa: E402
import rawlog  # noqa: E402


class Tail:
    """New complete JSON lines of a file from its end at creation; restarts on truncation."""

    def __init__(self, path):
        self.path = path
        self.offset = os.path.getsize(path) if os.path.exists(path) else 0

    def poll(self):
        if not os.path.exists(self.path):
            return []
        if os.path.getsize(self.path) < self.offset:
            self.offset = 0
        with open(self.path, 'rb') as f:
            f.seek(self.offset)
            data = f.read()
        end = data.rfind(b'\n') + 1
        self.offset += end
        out = []
        for line in data[:end].decode('utf-8', 'replace').splitlines():
            try:
                out.append(json.loads(line))
            except ValueError:
                pass
        return out


def refuse(why):
    sys.exit(f'gputap: refusing: {why}. Start RustClient.exe directly (the EAC-disabled launch, '
             'as for RenderDoc), never through Steam/Rust.exe.')


def wait_for_client():
    print(f'gputap: waiting for {guard.CLIENT} (start it directly, not through Steam)...', flush=True)
    while (pid := guard.client_pid()) is None:
        if bad := guard.eac_processes():
            refuse(f'{", ".join(bad)} running')
        time.sleep(0.05)
    if bad := guard.eac_processes():
        refuse(f'{", ".join(bad)} running')
    if bad := guard.client_eac_modules(pid):
        refuse(f'{guard.CLIENT} has {", ".join(bad)} loaded')
    return pid


class Host:
    def __init__(self, a):
        self.a = a
        self.root = REPO / 'out/state' / a.build / a.label / 'gputap-raw'
        self.cache = self.root / '_shaders'
        self.cache.mkdir(parents=True, exist_ok=True)
        self.scenes, self.pending = [], 0
        self.lock = threading.Lock()

    def on_message(self, m, data):
        if m.get('type') != 'send':
            print('agent:', m, flush=True)
            return
        p = m['payload']
        if p['type'] == 'shader':
            (self.cache / f"{p['key']}.dxbc").write_bytes(data)
        elif p['type'] == 'frame':
            out = self.root / p['scene']
            meta = {'build': self.a.build, 'scene': p['scene']}
            stats = rawlog.Writer(out, self.cache).write(p, data, meta)
            with self.lock:
                self.scenes.append(out)
                self.pending -= 1
            print(f"gputap: {p['scene']}: {stats['parsed_draws']} draws, "
                  f"{stats['unknown_shader_objects']} shader objects created before attach, "
                  f"{stats['log_bytes'] >> 10} KiB log, frame {stats['frame_ms']} ms -> {out}", flush=True)
            for k in ('log_full', 'shadow_overflow', 'keep_dropped', 'deferred_lists'):
                if stats[k]:
                    print(f'gputap: warning: {k} = {stats[k]}', flush=True)
        else:
            print('agent:', p, flush=True)

    def arm(self, script, scene):
        if script.exports_sync.arm(scene):
            with self.lock:
                self.pending += 1
            print(f'gputap: armed {scene}', flush=True)
        else:
            print(f'gputap: {scene}: a capture is still pending; skipped', flush=True)


def stdin_arms(host, script):
    n = 0
    for _ in sys.stdin:
        n += 1
        host.arm(script, f'manual-{n}')


class Decoder:
    """shader-oracle gputap in the background at below-normal priority, one at a time: a decode
    must not hold up arming the next pass's captures, nor take CPU from the client."""

    def __init__(self, a):
        self.a, self.proc, self.queue = a, None, []

    def start(self, scenes):
        exe = Path(self.a.oracle)
        if not exe.exists():
            print(f'gputap: no {exe}; decode later with shader-oracle gputap (README.md)', flush=True)
            return
        self.queue.append(list(scenes))
        self.poll()

    def poll(self):
        if self.proc is not None and self.proc.poll() is None:
            return
        self.proc = None
        if self.queue:
            scenes = self.queue.pop(0)
            flags = getattr(subprocess, 'BELOW_NORMAL_PRIORITY_CLASS', 0)
            self.proc = subprocess.Popen([self.a.oracle, 'gputap', ','.join(str(s) for s in scenes),
                                          '--build', self.a.build], creationflags=flags)

    def wait(self):
        while self.proc is not None or self.queue:
            if self.proc is not None:
                self.proc.wait()
            self.poll()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--build', default='26140533')
    ap.add_argument('--label', default=time.strftime('%Y%m%d-%H%M%S'))
    ap.add_argument('--signals', help='director signal.jsonl: one capture per `capture` line')
    ap.add_argument('--arm', action='store_true', help='capture one frame per Enter (manual-N)')
    ap.add_argument('--seconds', type=float, default=0.0, help='stop after (0 = until done/Ctrl-C)')
    ap.add_argument('--log-mb', type=int, default=256, help='armed-frame log size')
    ap.add_argument('--arena-mb', type=int, default=64, help='constant-buffer shadow arena')
    ap.add_argument('--decode', action='store_true', help='run shader-oracle gputap on exit')
    ap.add_argument('--oracle', default=str(REPO / 'target-oracle/release/shader-oracle.exe'))
    a = ap.parse_args()
    if not a.signals and not a.arm:
        ap.error('give --signals <signal.jsonl> and/or --arm')
    import frida

    pid = wait_for_client()
    host = Host(a)
    session = frida.attach(pid)
    src = (HERE / 'com.js').read_text(encoding='utf-8') + '\n' + (HERE / 'agent.js').read_text(encoding='utf-8')
    script = session.create_script(src)
    script.on('message', host.on_message)
    script.load()
    r = script.exports_sync.init({'hot': (HERE / 'hot.c').read_text(encoding='utf-8'),
                                  'logMb': a.log_mb, 'arenaMb': a.arena_mb})
    if r['refused']:
        session.detach()
        refuse(f'{guard.CLIENT} has {", ".join(r["refused"])} loaded')
    print(f'gputap: attached to pid {pid}; {len(r["hooks"])} functions hooked; raw -> {host.root}', flush=True)
    if a.arm:
        threading.Thread(target=stdin_arms, args=(host, script), daemon=True).start()
        print('gputap: press Enter to capture a frame', flush=True)
    tail = Tail(a.signals) if a.signals else None
    # Stays attached across director re-runs (decoding after each `done`) until the stop file.
    start, done = time.time(), False
    decoder = Decoder(a)
    guard.take_stop('gputap')
    try:
        while not a.seconds or time.time() - start < a.seconds:
            if guard.take_stop('gputap'):
                print('gputap: stop file seen; detaching', flush=True)
                break
            for ev in tail.poll() if tail else []:
                if ev.get('event') == 'capture':
                    host.arm(script, ev.get('scene') or 'frame')
                elif ev.get('event') == 'done':
                    done = True
            if done and host.pending <= 0:
                done = False
                if a.decode and host.scenes:
                    decoder.start(host.scenes)
                host.scenes = []
            decoder.poll()
            time.sleep(0.02)
    except (KeyboardInterrupt, frida.InvalidOperationError):
        pass
    finally:
        try:
            session.detach()
        except frida.InvalidOperationError:
            pass
    print(f'gputap: detached; frames under {host.root}')
    if a.decode and host.scenes:
        decoder.start(host.scenes)
    decoder.wait()


if __name__ == '__main__':
    main()
