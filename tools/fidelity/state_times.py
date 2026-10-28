"""state_times.py <scenes.toml> <vanilla-objects dir> <out.toml>: the scene file with each scene's
`time` set to the hour vanilla's TOD_Sky actually had at its dump (Cycle.Hour). The client eases
its clock toward the server's EnvSync and lags the scene time by ~0.005-0.01 h at capture, which
alone moved the sun 0.07-0.15 deg against ours (docs/client/STATE-DUMP.md § Session)."""
import json
import re
import sys
from pathlib import Path


def vanilla_hours(dump_dir):
    out = {}
    for p in Path(dump_dir).glob('*.json'):
        if p.name.endswith('.meta.json'):
            continue
        hour = json.loads(p.read_text(encoding='utf-8')).get('objects', {}).get('TOD_Sky', {}).get('Cycle', {}).get('Hour')
        if isinstance(hour, (int, float)):
            out[p.stem] = hour
    return out


def rewrite(text, hours):
    """Sets or replaces `time` inside each [[scene]] block whose name has a vanilla hour."""
    blocks = re.split(r'(?m)^(?=\[\[scene\]\])', text)
    out = [blocks[0]]
    for b in blocks[1:]:
        m = re.search(r'(?m)^name\s*=\s*"([^"]+)"', b)
        hour = hours.get(m.group(1)) if m else None
        if hour is not None:
            line = f'time = {hour!r}'
            b = re.sub(r'(?m)^time\s*=.*$', line, b) if re.search(r'(?m)^time\s*=', b) else b.rstrip('\n') + f'\n{line}\n\n'
        out.append(b)
    return ''.join(out)


def main():
    scenes, dumps, dest = sys.argv[1:4]
    hours = vanilla_hours(dumps)
    Path(dest).write_text(rewrite(Path(scenes).read_text(encoding='utf-8'), hours), encoding='utf-8')
    print(f'state_times: {len(hours)} scene hours from vanilla -> {dest}')


if __name__ == '__main__':
    main()
