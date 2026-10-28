"""Host side of the state dump (docs/client/STATE-DUMP.md): when to ask the agent for a dump
(director `capture` signals, --dump-every), reassembling its chunks, and writing schema files to
out/state/<build>/<label>/vanilla-objects/<scene>.json."""
import json
import os
import re
from pathlib import Path

import gh_env
import unity_enums

SOURCE = 'vanilla-objects'
SETTER_TYPES = [('Float', 'float'), ('Int', 'int'), ('Vector', 'vector'), ('Color', 'vector'),
                ('Matrix', 'matrix'), ('Texture', 'texture')]


def setter_type(fn):
    return next((t for k, t in SETTER_TYPES if k in fn), None)


def global_types(build):
    """{name: type} of every shader global earlier traces saw set: read back on each dump even
    when this session's trace hasn't seen the setter yet."""
    out = {}
    for p in (gh_env.build_dir(build) / 'runtime').glob('*/latest.json'):
        for e in json.loads(p.read_text(encoding='utf-8'))['entries']:
            if e['kind'] in ('global', 'cmd_global') and e.get('name') and setter_type(e['fn']):
                out.setdefault(e['name'], setter_type(e['fn']))
    return out


class Tail:
    """New complete JSON lines of a file, from its end at creation; restarts on truncation."""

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


def client_cfg(exe):
    """The client's convars as saved in <install>/cfg/client.cfg ({"graphics.fov": "90", ...}).
    Rust writes the file on quit, so in-session changes show up after a restart."""
    path = Path(exe).parent / 'cfg' / 'client.cfg' if exe else None
    if path is None or not path.exists():
        return {'$missing': str(path)}
    out = {}
    for line in path.read_text(encoding='utf-8', errors='replace').splitlines():
        m = re.match(r'\s*([\w.]+)\s+"?(.*?)"?\s*$', line)
        if m:
            out[m.group(1)] = m.group(2)
    return out


def scene_name(s):
    return re.sub(r'[^A-Za-z0-9_.-]', '_', s)


class Sink:
    """Collects `state_chunk` messages and writes each finished dump as a schema file."""

    def __init__(self, build, label, callers):
        self.build, self.callers = build, callers
        self.exe = None
        self.dir = gh_env.REPO / 'out/state' / build / label / SOURCE
        self.parts = {}
        self.written = []

    def on_chunk(self, m):
        self.parts.setdefault(m['id'], []).append(m['data'])
        if m['last']:
            self.write(m['scene'], json.loads(''.join(self.parts.pop(m['id']))))

    def by(self, raw):
        return self.callers(raw) if raw else None

    def props(self, props):
        """Drops untyped or valueless entries, names textures' enums, resolves `by` to the caller."""
        out = {}
        for k, e in props.items():
            if not e.get('type') or 'value' not in e:
                continue
            if e['type'] == 'texture':
                unity_enums.texture(e['value'])
            if 'by' in e:
                e['by'] = self.by(e['by'])
            out[k] = e
        return out

    def write(self, scene, raw):
        meta = raw.pop('meta', {})
        raw['globals'] = self.props(raw['globals'])
        raw['compute'] = {k: self.props(v) for k, v in raw['compute'].items()}
        for m in raw['materials']:
            m['name'] = m.get('name') or ''
            m['shader'] = m.get('shader') or ''
            m['props'] = self.props(m['props'])
        for light in raw['lights']:
            light['name'] = light.get('name') or ''
            light['type'] = light.get('type') or 'Unknown'
        raw['objects']['ConVars'] = client_cfg(self.exe)
        doc = {'schema': 1, 'source': SOURCE, 'build': self.build, 'scene': scene, 't_ms': meta.get('t_ms', 0),
               'globals': raw['globals'], 'keywords': sorted(set(k for k in raw['keywords'] if k)),
               'materials': raw['materials'], 'compute': raw['compute'], 'lights': raw['lights'],
               'render_settings': raw['render_settings'], 'objects': raw['objects']}
        self.dir.mkdir(parents=True, exist_ok=True)
        path = self.dir / f'{scene_name(scene)}.json'
        # Streamed: json.dumps of a ~60 MB dump builds every chunk in memory first (MemoryError
        # next to the client).
        with open(path, 'w', encoding='utf-8') as f:
            json.dump(doc, f, indent=1)
        (self.dir / f'{scene_name(scene)}.meta.json').write_text(json.dumps(meta, indent=1), encoding='utf-8')
        self.written.append(path)
        print(f"state: {scene}: {len(doc['materials'])} materials, {len(doc['globals'])} globals, "
              f"{len(doc['keywords'])} keywords, {len(doc['lights'])} lights; {meta.get('work_ms')} ms over "
              f"{meta.get('windows')} frames (max task {meta.get('max_task_ms')} ms), "
              f"{len(meta.get('errors', []))} errors -> {path}", flush=True)
        if meta.get('getters_missing'):
            print(f"state: getters not resolved: {meta['getters_missing']}", flush=True)


class Triggers:
    """Which scenes to dump now: one per director `capture` signal, plus one every `every` s."""

    def __init__(self, signals, every, now):
        self.tail = Tail(signals) if signals else None
        self.every, self.next, self.n = every, now + every if every else None, 0

    def due(self, now):
        out = []
        if self.tail is not None:
            out += [s.get('scene') or 'frame' for s in self.tail.poll() if s.get('event') == 'capture']
        if self.next is not None and now >= self.next:
            out.append(f'manual-{self.n}')
            self.n += 1
            self.next = now + self.every
        return out
