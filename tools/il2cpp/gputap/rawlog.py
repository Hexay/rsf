"""Turns one armed frame from agent.js (binary log + object descriptions) into the raw capture
directory that `shader-oracle gputap` decodes. Layout: README.md § Raw capture."""
import hashlib
import json
import shutil
import struct
from pathlib import Path

STAGES = ['vs', 'hs', 'ds', 'gs', 'ps', 'cs']
CALLS = ['Draw', 'DrawIndexed', 'DrawInstanced', 'DrawIndexedInstanced', 'DrawInstancedIndirect',
         'DrawIndexedInstancedIndirect', 'DrawAuto', 'Dispatch', 'DispatchIndirect']
# Meaningful arguments per call (indirect calls: only the args-buffer offset).
ARGS = [slice(0, 2), slice(0, 3), slice(0, 4), slice(0, 5), slice(1, 2), slice(1, 2), slice(0, 0),
        slice(0, 3), slice(1, 2)]
UNKNOWN = 0xFFFFFFFF
T_DRAW, T_CONTENT, T_END = 1, 2, 0xE0
HEAD = struct.Struct('<8I')
BLOCK = struct.Struct('<18Q4f2I8x')

DXGI = {0: 'UNKNOWN', 2: 'R32G32B32A32_FLOAT', 3: 'R32G32B32A32_UINT', 6: 'R32G32B32_FLOAT',
        10: 'R16G16B16A16_FLOAT', 11: 'R16G16B16A16_UNORM', 13: 'R16G16B16A16_SNORM',
        16: 'R32G32_FLOAT', 19: 'R32G8X24_TYPELESS', 20: 'D32_FLOAT_S8X24_UINT',
        21: 'R32_FLOAT_X8X24_TYPELESS', 24: 'R10G10B10A2_UNORM', 26: 'R11G11B10_FLOAT',
        27: 'R8G8B8A8_TYPELESS', 28: 'R8G8B8A8_UNORM', 29: 'R8G8B8A8_UNORM_SRGB', 31: 'R8G8B8A8_SNORM',
        34: 'R16G16_FLOAT', 35: 'R16G16_UNORM', 39: 'R32_TYPELESS', 40: 'D32_FLOAT', 41: 'R32_FLOAT',
        42: 'R32_UINT', 44: 'R24G8_TYPELESS', 45: 'D24_UNORM_S8_UINT', 46: 'R24_UNORM_X8_TYPELESS',
        49: 'R8G8_UNORM', 53: 'R16_TYPELESS', 54: 'R16_FLOAT', 55: 'D16_UNORM', 56: 'R16_UNORM',
        57: 'R16_UINT', 61: 'R8_UNORM', 62: 'R8_UINT', 65: 'A8_UNORM', 71: 'BC1_UNORM',
        72: 'BC1_UNORM_SRGB', 74: 'BC2_UNORM', 77: 'BC3_UNORM', 78: 'BC3_UNORM_SRGB', 80: 'BC4_UNORM',
        83: 'BC5_UNORM', 87: 'B8G8R8A8_UNORM', 91: 'B8G8R8A8_UNORM_SRGB', 95: 'BC6H_UF16',
        96: 'BC6H_SF16', 98: 'BC7_UNORM', 99: 'BC7_UNORM_SRGB'}


def fnv64(b):
    h = 0xcbf29ce484222325
    for x in b:
        h = ((h ^ x) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
    return f'{h:016x}'


def texture(desc):
    """The schema's texture encoding of a described view."""
    if not desc or desc.get('kind') not in ('srv', 'rtv', 'dsv'):
        return None
    fmt = desc.get('format', desc.get('view_format'))
    return {'name': desc.get('name'), 'width': desc.get('width'), 'height': desc.get('height'),
            'format': DXGI.get(fmt, str(fmt)), 'dim': desc.get('dim')}


def parse(log):
    """(draws, contents): draws as dicts of raw pointers; contents[(buf, version, offset)] = bytes."""
    draws, contents, i = [], {}, 0
    while i + 4 <= len(log) and struct.unpack_from('<I', log, i)[0] == T_DRAW:
        _, seq, kind, *args = HEAD.unpack_from(log, i)
        b = BLOCK.unpack_from(log, i + HEAD.size)
        i += HEAD.size + BLOCK.size
        d = {'seq': seq, 'kind': kind, 'args': args, 'shaders': b[0:6], 'rtv': b[6:14], 'dsv': b[14],
             'blend': b[15], 'depth': b[16], 'raster': b[17], 'blend_factor': list(b[18:22]),
             'sample_mask': b[22], 'stencil_ref': b[23], 'cbs': [], 'srvs': []}
        while True:
            tag = struct.unpack_from('<I', log, i)[0]
            if tag == T_END:
                i += 4
                break
            if tag == T_CONTENT:
                n, buf, ver, off = struct.unpack_from('<IQII', log, i + 4)
                contents[(buf, ver, off)] = bytes(log[i + 24:i + 24 + n])
                i += 24 + ((n + 3) & ~3)
            elif tag & 0xF0 == 0xC0:
                slot, buf, ver, first, num = struct.unpack_from('<IQIII', log, i + 4)
                d['cbs'].append((tag & 0xF, slot, buf, ver, first, num))
                i += 32
            elif tag & 0xF0 == 0x50:
                slot, view = struct.unpack_from('<IQ', log, i + 4)
                d['srvs'].append((tag & 0xF, slot, view))
                i += 16
            else:
                raise ValueError(f'bad log tag {tag:#x} at {i}')
        draws.append(d)
    return draws, contents


def cb_bytes(contents, objects, buf, ver, first, num):
    off, n = first * 16, num * 16
    if ver == UNKNOWN:
        o = objects.get(f'0x{buf:x}', {})
        return bytes.fromhex(o['bytes'])[off:off + n] if o.get('bytes') else None
    if (buf, ver, off) in contents:
        return contents[(buf, ver, off)]
    whole = contents.get((buf, ver, 0))
    return whole[off:off + n] if whole is not None else None


class Writer:
    """One scene directory: frame.json, shaders/<key>.dxbc, cb/<hash>.bin."""

    def __init__(self, out, shader_cache):
        self.out, self.cache = Path(out), Path(shader_cache)
        (self.out / 'shaders').mkdir(parents=True, exist_ok=True)
        (self.out / 'cb').mkdir(exist_ok=True)

    def blob(self, b):
        name = hashlib.blake2b(b, digest_size=8).hexdigest() + '.bin'
        p = self.out / 'cb' / name
        if not p.exists():
            p.write_bytes(b)
        return name

    def shader(self, key):
        src = self.cache / f'{key}.dxbc'
        if not src.exists():
            return False
        dst = self.out / 'shaders' / src.name
        if not dst.exists():
            shutil.copyfile(src, dst)
        return True

    def write(self, msg, log, meta):
        objects, known = msg['objects'], msg['shaders']
        draws, contents = parse(log)
        state = lambda p: fnv64(bytes.fromhex(objects[f'0x{p:x}']['desc'])) if p and f'0x{p:x}' in objects else None
        unknown, out = set(), []
        for d in draws:
            stages = {}
            for st, sp in enumerate(d['shaders']):
                if not sp:
                    continue
                key = known.get(f'0x{sp:x}')
                if key is None or not self.shader(key):
                    unknown.add(sp)
                    key = None
                stages[STAGES[st]] = {'shader': key, 'object': f'0x{sp:x}', 'cbuffers': [], 'srvs': []}
            for st, slot, buf, ver, first, num in d['cbs']:
                b = cb_bytes(contents, objects, buf, ver, first, num)
                stages[STAGES[st]]['cbuffers'].append(
                    {'slot': slot, 'blob': self.blob(b) if b is not None else None,
                     'first': first, 'num': num, 'size': len(b) if b is not None else 0})
            for st, slot, view in d['srvs']:
                stages[STAGES[st]]['srvs'].append({'slot': slot, 'texture': texture(objects.get(f'0x{view:x}'))})
            entry = {'seq': d['seq'], 'call': CALLS[d['kind']], 'kind': 'dispatch' if d['kind'] >= 7 else 'draw',
                     'args': d['args'][ARGS[d['kind']]], 'stages': stages}
            if d['kind'] < 7:
                entry['targets'] = [texture(objects.get(f'0x{p:x}')) for p in d['rtv'] if p]
                entry['depth_target'] = texture(objects.get(f"0x{d['dsv']:x}")) if d['dsv'] else None
                entry['state'] = {'blend': state(d['blend']), 'depth': state(d['depth']),
                                  'raster': state(d['raster']), 'blend_factor': d['blend_factor'],
                                  'sample_mask': d['sample_mask'], 'stencil_ref': d['stencil_ref']}
            out.append(entry)
        frame = {'gputap': 1, **meta, 't_ms': msg['t_ms'], 'stats': {**msg['stats'],
                 'parsed_draws': len(out), 'unknown_shader_objects': len(unknown)}, 'draws': out}
        (self.out / 'frame.json').write_text(json.dumps(frame), encoding='utf-8')
        return frame['stats']
