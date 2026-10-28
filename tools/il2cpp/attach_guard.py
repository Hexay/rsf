"""Attach guard shared by the runtime injectors (tracer, gputap): only a RustClient.exe the user
started directly, never while an EAC process runs or the client has an anti-cheat module loaded."""
import csv
import io
import re
import subprocess
from pathlib import Path

CLIENT = 'RustClient.exe'
STOP_DIR = Path(__file__).resolve().parents[2] / 'out' / 'il2cpp'


def stop_file(tool):
    """`touch` it to stop `tool` (trace, gputap) cleanly. Never kill an injector's Python: the
    client then crashes in frida-agent.dll (its hooks outlive the host)."""
    return STOP_DIR / f'{tool}.stop'


def take_stop(tool):
    try:
        stop_file(tool).unlink()
        return True
    except FileNotFoundError:
        return False
EAC = re.compile(r'easyanticheat|start_protected_game|^rust\.exe$|anticheat', re.I)


def tasklist(*args):
    out = subprocess.run(['tasklist', '/fo', 'csv', '/nh', *args], capture_output=True, text=True).stdout
    return [row for row in csv.reader(io.StringIO(out)) if len(row) > 1]


def eac_processes():
    return sorted({r[0] for r in tasklist() if EAC.search(r[0])})


def client_pid():
    """The one running client's pid, or None. Exits when several run: a stale (e.g. frozen) instance
    would otherwise take the attach."""
    rows = tasklist('/fi', f'imagename eq {CLIENT}')
    if len(rows) > 1:
        raise SystemExit(f'{len(rows)} {CLIENT} running (pids {", ".join(r[1] for r in rows)}); '
                         'close the extra ones and re-run')
    return int(rows[0][1]) if rows else None


def client_eac_modules(pid):
    rows = tasklist('/m', '/fi', f'pid eq {pid}')
    mods = ','.join(r[2] for r in rows if len(r) > 2)
    return [m for m in mods.split(',') if 'anticheat' in m.lower()]
