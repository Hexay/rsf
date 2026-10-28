"""state_match.py <scenes.toml> <vanilla-objects dir> <out.toml> [vanilla-gpu dir]: the scene file posed as vanilla
actually was at its dump, so our side renders like for like (docs/client/STATE-DUMP.md § Session):
- `time` = TOD_Sky.Cycle.Hour: the client eases its clock toward the server's EnvSync and lags the
  scene time by ~0.005-0.01 h at capture (0.07-0.15 deg of sun alone).
- `pos` = Camera.position minus the eye offset: the player settles on the ground after placement,
  off the scene point by up to ~0.1 m per axis.
- `yaw`/`pitch` = Camera.rotation: the view lands up to ~0.2 deg off the forced angles.
- `engine_time` = the GPU frame's `_DetailScrollOffset` / `_VolumeCloudsWindVector`: the cloud
  scroll clock is engineTime plus the real time since EnvSync arrived (~1 s past the pin)."""
import json
import math
import re
import sys
from pathlib import Path

EYE_HEIGHT = 1.5  # PlayerEyes.EyeOffset (rsf_client::movement::EYE_HEIGHT)
MAX_CAMERA_DRIFT = 0.5  # metres between the object dump's camera and its GPU frame's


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
        cam = objects.get('Camera', {})
        pos, rot = cam.get('position'), cam.get('rotation')
        if isinstance(pos, list) and len(pos) == 3:
            pose['pos'] = [pos[0], pos[1] - EYE_HEIGHT, pos[2]]
        if isinstance(rot, list) and len(rot) == 4:
            pose['yaw'], pose['pitch'] = yaw_pitch(rot)
        out[p.stem] = pose
    return out


def gpu_frames(gpu_dir):
    """{scene: {'cam': [x, y, z], 'engine_time': s}} from the GPU dumps; the scroll clock is the
    cloud detail scroll over the wind (larger wind axis)."""
    out = {}
    for p in Path(gpu_dir).glob('*.json'):
        if p.name.endswith('.meta.json'):
            continue
        d = json.loads(p.read_text(encoding='utf-8'))
        frame = {}
        cam = d.get('globals', {}).get('_WorldSpaceCameraPos', {}).get('value')
        if cam:
            frame['cam'] = cam[:3]
        march = d.get('compute', {}).get('CloudMarch', {})
        detail = march.get('_DetailScrollOffset', {}).get('value')
        wind = march.get('_VolumeCloudsWindVector', {}).get('value')
        if detail and wind:
            i = 0 if abs(wind[0]) >= abs(wind[1]) else 1
            if abs(wind[i]) > 1e-6:
                frame['engine_time'] = detail[i] / wind[i]
        out[p.stem] = frame
    return out


def yaw_pitch(q):
    """Unity quaternion (x, y, z, w) -> scene degrees: yaw 0 = +z, 90 = +x; pitch + looks down."""
    x, y, z, w = q
    fx = 2 * (x * z + w * y)
    fy = 2 * (y * z - w * x)
    fz = 1 - 2 * (x * x + y * y)
    return math.degrees(math.atan2(fx, fz)) % 360, -math.degrees(math.asin(max(-1.0, min(1.0, fy))))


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
    for scene, frame in (gpu_frames(sys.argv[4]) if len(sys.argv) > 4 else {}).items():
        pose = poses.setdefault(scene, {})
        pos, cam = pose.get('pos'), frame.get('cam')
        # A late object dump (queued into the next scene) poses the wrong moment: keep the scene file's.
        if pos and cam and math.dist([pos[0], pos[1] + EYE_HEIGHT, pos[2]], cam) > MAX_CAMERA_DRIFT:
            print(f'state_match: {scene}: object dump camera {pos} is not the GPU frame\'s {cam}; not matched')
            poses[scene] = {}
            continue
        if 'engine_time' in frame:
            pose['engine_time'] = frame['engine_time']
    Path(dest).write_text(rewrite(Path(scenes).read_text(encoding='utf-8'), poses), encoding='utf-8')
    n = lambda k: sum(k in p for p in poses.values())
    print(f"state_match: {n('time')} hours, {n('pos')} positions, {n('yaw')} view angles, {n('engine_time')} scroll clocks from vanilla -> {dest}")


if __name__ == '__main__':
    main()
