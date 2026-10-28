"""state_match.py <scenes.toml> <vanilla-objects dir> <out.toml>: the scene file posed as vanilla
actually was at its dump, so our side renders like for like (docs/client/STATE-DUMP.md § Session):
- `time` = TOD_Sky.Cycle.Hour: the client eases its clock toward the server's EnvSync and lags the
  scene time by ~0.005-0.01 h at capture (0.07-0.15 deg of sun alone).
- `pos` = Camera.position minus the eye offset: the player settles on the ground after placement,
  off the scene point by up to ~0.1 m per axis."""
import json
import re
import sys
from pathlib import Path

EYE_HEIGHT = 1.5  # PlayerEyes.EyeOffset (rsf_client::movement::EYE_HEIGHT)


def vanilla_poses(dump_dir):
    """{scene: {'time': hour, 'pos': [x, feet, z]}}, each key only when vanilla's dump has it."""
    out = {}
    for p in Path(dump_dir).glob('*.json'):
        if p.name.endswith('.meta.json'):
            continue
        objects = json.loads(p.read_text(encoding='utf-8')).get('objects', {})
        pose = {}
        hour = objects.get('TOD_Sky', {}).get('Cycle', {}).get('Hour')
        if isinstance(hour, (int, float)):
            pose['time'] = hour
        cam = objects.get('Camera', {}).get('position')
        if isinstance(cam, list) and len(cam) == 3:
            pose['pos'] = [cam[0], cam[1] - EYE_HEIGHT, cam[2]]
        out[p.stem] = pose
    return out


def set_key(block, key, value):
    line = f'{key} = {value}'
    if re.search(rf'(?m)^{key}\s*=', block):
        return re.sub(rf'(?m)^{key}\s*=.*$', line, block)
    return block.rstrip('\n') + f'\n{line}\n\n'


def rewrite(text, poses):
    blocks = re.split(r'(?m)^(?=\[\[scene\]\])', text)
    out = [blocks[0]]
    for b in blocks[1:]:
        m = re.search(r'(?m)^name\s*=\s*"([^"]+)"', b)
        for key, value in (poses.get(m.group(1), {}) if m else {}).items():
            b = set_key(b, key, repr(value))
        out.append(b)
    return ''.join(out)


def main():
    scenes, dumps, dest = sys.argv[1:4]
    poses = vanilla_poses(dumps)
    Path(dest).write_text(rewrite(Path(scenes).read_text(encoding='utf-8'), poses), encoding='utf-8')
    n = lambda k: sum(k in p for p in poses.values())
    print(f"state_match: {n('time')} hours, {n('pos')} positions from vanilla -> {dest}")


if __name__ == '__main__':
    main()
