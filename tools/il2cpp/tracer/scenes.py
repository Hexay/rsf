"""scenes.py <runtime dir> <director signal.jsonl> <server.log> : one trace snapshot per director
scene, written as <runtime dir>/scene-<name>.json (the first snapshot taken after the capture
signal, within the scene's hold). The director's t_ms counts from its "director: N scenes" log
line, which anchors the signal clock to wall time."""
import json
import re
import sys
from datetime import datetime
from pathlib import Path


def director_epoch(server_log):
    for line in open(server_log, encoding='utf-8', errors='replace'):
        if 'director:' in line and 'scenes' in line:
            stamp = re.search(r'(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z', line).group(1)
            return datetime.fromisoformat(stamp + '+00:00').timestamp()
    sys.exit('no "director: N scenes" line in the server log')


def main():
    run, signals, server_log = Path(sys.argv[1]), sys.argv[2], sys.argv[3]
    epoch = director_epoch(server_log)
    snaps = []
    for p in sorted(run.glob('snapshot-*.json')):
        s = json.loads(p.read_text(encoding='utf-8'))
        if 'wall' in s:
            snaps.append((s['wall'], p, s))
    for line in open(signals, encoding='utf-8'):
        ev = json.loads(line)
        if ev['event'] != 'capture':
            continue
        at = epoch + ev['t_ms'] / 1000.0
        hold = ev.get('hold_ms', 8000) / 1000.0
        hit = next(((w, p, s) for w, p, s in snaps if at <= w <= at + hold), None)
        if hit is None:
            print(f"{ev['scene']}: no snapshot within {hold:.0f} s of the capture")
            continue
        (run / f"scene-{ev['scene']}.json").write_text(json.dumps(hit[2]), encoding='utf-8')
        print(f"{ev['scene']}: {hit[1].name} (+{hit[0] - at:.1f} s), {len(hit[2]['entries'])} values")


if __name__ == '__main__':
    main()
