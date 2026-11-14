"""An NPC's first body divergence from vanilla: vanilla's NPCPlayer.TickMovement body (`@x,y,z` in
det-invokes.txt) vs ours' `npc tick ... body [..]` trace line (RUST_LOG=rsf_server::npc=trace),
paired by det frame (ours' SimTime frame - 2). Body against body: an agent's `next` runs ahead of
the body after a stop. docs/server/NPCS.md § Live brains.

usage: npc-firstdiv.py det-invokes.txt trace.log vanilla_id ours_id [tol_cm] [--all]"""
import re
import struct
import sys

args = [a for a in sys.argv[1:] if a != "--all"]
show_all = "--all" in sys.argv
inv, log, vid, oid = args[:4]
tol = float(args[4]) / 100 if len(args) > 4 else 0.01

van = {}
for line in open(inv):
    p = line.split(" ")
    if len(p) > 9 and p[6] == vid and p[4] == "NPCPlayer.TickMovement":
        w = line.rstrip("\n").rsplit("@", 1)[1].split(",")
        van[int(p[0])] = [struct.unpack(">f", bytes.fromhex(x))[0] for x in w]
tick = re.compile(r"npc tick f(\d+) " + oid + r" body \[([^\]]*)\]")
raw = {}
for line in open(log):
    m = tick.search(line)
    if m:
        raw[int(m.group(1))] = [float(x) for x in m.group(2).split(",")]
# the SimTime→det offset the most tick frames agree on (2 for frame-phase systems, 1 for invokes)
off = max(range(0, 4), key=lambda k: sum((f - k) in van for f in raw))
ours = {f - off: p for f, p in raw.items()}
print("frame offset %d" % off)
if not van or not ours:
    sys.exit("no ticks: vanilla %d, ours %d (trace needs rsf_server::npc=trace)" % (len(van), len(ours)))

start = max(min(van), min(ours))
frames = sorted(f for f in van if f >= start)
found = 0
for f in frames:
    # a tick one frame off vanilla's is a phase difference, reported only with its body
    g = next((g for g in (f, f - 1, f + 1) if g in ours), None)
    v, o = van[f], ours.get(g)
    if o is None:
        print("c%d: vanilla ticks, ours not within a frame (%s)" % (f, [round(x, 4) for x in v]))
        found += 1
    elif g != f and max(abs(v[i] - o[i]) for i in range(3)) > tol:
        print("c%d: ours ticked c%d, vanilla %s ours %s" % (f, g, [round(x, 4) for x in v], [round(x, 4) for x in o]))
        found += 1
    else:
        d = max(abs(v[0] - o[0]), abs(v[1] - o[1]), abs(v[2] - o[2]))
        if d <= tol:
            continue
        print("c%d: vanilla %s ours %s d %.4f" % (f, [round(x, 4) for x in v], [round(x, 4) for x in o], d))
        found += 1
    if not show_all and found >= 3:
        break
if not found:
    print("all %d ticks from c%d match" % (len(frames), start))
