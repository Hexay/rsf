"""fromrdc.py <rdc export>/<scene> <out raw dir> : a `fidelity rdc export` scene (draws/ and
consts/ dumps) rewritten as a gputap raw capture, so `shader-oracle gputap` can be checked against
`shader-oracle runtime` on the same bytes (README.md § Decoder check). seq = RenderDoc event id."""
import json
import re
import sys
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import rawlog  # noqa: E402

DIMS = {'Texture1D': '1D', 'Texture1DArray': '1DArray', 'Texture2D': '2D', 'Texture2DArray': '2DArray',
        'Texture2DMS': '2DMS', 'Texture3D': '3D', 'TextureCube': 'Cube', 'TextureCubeArray': 'CubeArray',
        'Buffer': 'Buffer'}


def shader_key(code):
    return f'{code[4:20].hex()}-{len(code)}'


def convert(export, out):
    export, out = Path(export), Path(out)
    w = rawlog.Writer(out, out / 'shaders')
    draws = []
    for draw_json in sorted(export.glob('*/*/draw.json')):
        if draw_json.parent.parent.name not in ('draws', 'consts'):
            continue
        d = json.loads(draw_json.read_text(encoding='utf-8'))
        stages = {}
        for st, s in d['stages'].items():
            code = (draw_json.parent / s['code']).read_bytes()
            key = shader_key(code)
            (out / 'shaders' / f'{key}.dxbc').write_bytes(code)
            cbs = [{'slot': c['slot'], 'blob': w.blob((draw_json.parent / c['file']).read_bytes())}
                   for c in s['cbuffers'] if c.get('file')]
            srvs = [{'slot': t['slot'], 'texture': {'name': t.get('name'), 'width': t['width'],
                     'height': t['height'], 'format': t['view_format'],
                     'dim': DIMS.get(t['texture_type'], t['texture_type'])}} for t in s['textures']]
            stages[st] = {'shader': key, 'cbuffers': cbs, 'srvs': srvs}
        call = re.search(r'::(\w+)\(', d['name'])
        draws.append({'seq': d['eid'], 'call': call.group(1) if call else d['name'], 'kind': 'draw',
                      'args': [], 'stages': stages, 'source': draw_json.parent.parent.name})
    draws.sort(key=lambda x: x['seq'])
    frame = {'gputap': 1, 'build': 'rdc', 'scene': export.name, 't_ms': 0,
             'stats': {'from_rdc': str(export)}, 'draws': draws}
    (out / 'frame.json').write_text(json.dumps(frame), encoding='utf-8')
    print(f'fromrdc: {export.name}: {len(draws)} draws -> {out}')


if __name__ == '__main__':
    convert(sys.argv[1], sys.argv[2])
