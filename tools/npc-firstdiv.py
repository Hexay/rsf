"""An NPC's first body divergence from vanilla. Vanilla's body is sampled at NPCPlayer.TickMovement
(`@x,y,z` in det-invokes.txt; that invoke moves nothing for BaseNavigator NPCs, LegacyNavigation
off: the body moves in BaseAIBrain.TickMovement, whose det-invokes sender id is 0). Ours' body as of
that det frame is the next `npc tick f… <uid> body [..]` line after it (each line prints the body
before its tick moves it; RUST_LOG=rsf_server::npc=trace). Ours' SimTime frame - off = det frame.
docs/server/NPCS.md § Live brains.

usage: npc-firstdiv.py det-invokes.txt trace.log vanilla_id ours_id [tol_cm] [--off N] [--all]"""
import bisect
import re
import struct
import sys

argv = sys.argv[1:]
show_all = "--all" in argv
off = int(argv[argv.index("--off") + 1]) if "--off" in argv else 2
args = [a for i, a in enumerate(argv) if a != "--all" and a != "--off" and (i == 0 or argv[i - 1] != "--off")]
inv, log, vid, oid = args[:4]
tol = float(args[4]) / 100 if len(args) > 4 else 0.01

van = []
for line in open(inv):
    p = line.split(" ")
    if len(p) > 9 and p[6] == vid and p[4] == "NPCPlayer.TickMovement":
        w = line.rstrip("\n").rsplit("@", 1)[1].split(",")
        van.append((int(p[0]), [struct.unpack(">f", bytes.fromhex(x))[0] for x in w]))
tick = re.compile(r"npc tick f(\d+) " + oid + r" body \[([^\]]*)\]")
ours = []
for line in open(log):
    m = tick.search(line)
    if m:
        ours.append((int(m.group(1)) - off, [float(x) for x in m.group(2).split(",")]))
if not van or not ours:
    sys.exit("no ticks: vanilla %d, ours %d (trace needs rsf_server::npc=trace)" % (len(van), len(ours)))

frames = [f for f, _ in ours]
found = checked = 0
for f, v in van:
    i = bisect.bisect_left(frames, f + 1)
    if f < frames[0] or i >= len(ours):
        continue
    checked += 1
    o = ours[i][1]
    d = max(abs(a - b) for a, b in zip(v, o))
    if d <= tol:
        continue
    print("c%d: vanilla %s ours %s d %.4f (ours' next tick c%d)" % (f, [round(x, 4) for x in v], [round(x, 4) for x in o], d, ours[i][0]))
    found += 1
    if not show_all and found >= 3:
        break
if not found:
    print("all %d samples match" % checked)
