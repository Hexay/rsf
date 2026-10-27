"""Attach guard shared by the runtime injectors (tracer, gputap): only a RustClient.exe the user
started directly, never while an EAC process runs or the client has an anti-cheat module loaded."""
import csv
import io
import re
import subprocess

CLIENT = 'RustClient.exe'
EAC = re.compile(r'easyanticheat|start_protected_game|^rust\.exe$|anticheat', re.I)


def tasklist(*args):
    out = subprocess.run(['tasklist', '/fo', 'csv', '/nh', *args], capture_output=True, text=True).stdout
    return [row for row in csv.reader(io.StringIO(out)) if len(row) > 1]


def eac_processes():
    return sorted({r[0] for r in tasklist() if EAC.search(r[0])})


def client_pid():
    rows = tasklist('/fi', f'imagename eq {CLIENT}')
    return int(rows[0][1]) if rows else None


def client_eac_modules(pid):
    rows = tasklist('/m', '/fi', f'pid eq {pid}')
    mods = ','.join(r[2] for r in rows if len(r) > 2)
    return [m for m in mods.split(',') if 'anticheat' in m.lower()]
