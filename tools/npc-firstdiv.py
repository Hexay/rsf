"""An NPC's first body divergence from vanilla. The body moves in BaseAIBrain.TickMovement (an invoke,
det-invokes sender id 0; NPCPlayer.TickMovement moves nothing with LegacyNavigation off): each such
line's `@x,y,z` is the body before that tick moves it, as ours' `npc tick f… <uid> body [..]` trace
line (RUST_LOG=rsf_server::npc=trace). The vanilla NPC's brain invoke is the one first sitting at the
NPC's first NPCPlayer.TickMovement pose. Ours' SimTime frame - off = det frame; ticks pair by frame.
docs/server/NPCS.md § Live brains.

usage: npc-firstdiv.py det-invokes.txt trace.log vanilla_id ours_id [tol_cm] [--off N] [--all]"""
import re
import struct
import sys

argv = sys.argv[1:]
show_all = "--all" in argv
off = int(argv[argv.index("--off") + 1]) if "--off" in argv else 2
args = [a for i, a in enumerate(argv) if a != "--all" and a != "--off" and (i == 0 or argv[i - 1] != "--off")]
inv, log, vid, oid = args[:4]
tol = float(args[4]) / 100 if len(args) > 4 else 0.01

first, brains = None, {}
for line in open(inv):
    p = line.split(" ")
    if len(p) <= 9 or "@" not in line or p[4] not in ("NPCPlayer.TickMovement", "BaseAIBrain.TickMovement"):
        continue
    pos = [struct.unpack(">f", bytes.fromhex(x))[0] for x in line.rstrip("\n").rsplit("@", 1)[1].split(",")]
    if p[4] == "BaseAIBrain.TickMovement":
        brains.setdefault(p[2], []).append((int(p[0]), pos))
    elif p[6] == vid and first is None:
        first = (int(p[0]), pos)
if first is None:
    sys.exit("no NPCPlayer.TickMovement for %s" % vid)
van = next((ticks for ticks in brains.values() if any(f <= first[0] + 2 and v == first[1] for f, v in ticks[:8])), None)
tick = re.compile(r"npc tick f(\d+) " + oid + r" body \[([^\]]*)\]")
ours = {}
for line in open(log):
    m = tick.search(line)
    if m:
        ours[int(m.group(1)) - off] = [float(x) for x in m.group(2).split(",")]
if not van or not ours:
    sys.exit("no ticks: vanilla %d, ours %d (trace needs rsf_server::npc=trace)" % (len(van or []), len(ours)))

found = checked = 0
for f, v in van:
    o = ours.get(f)
    if o is None:
        if min(ours) <= f <= max(ours):
            print("c%d: vanilla ticks, ours doesn't" % f)
            found += 1
        continue
    checked += 1
    d = max(abs(a - b) for a, b in zip(v, o))
    if d > tol:
        print("c%d: vanilla %s ours %s d %.4f" % (f, [round(x, 4) for x in v], [round(x, 4) for x in o], d))
        found += 1
    if found and not show_all and found >= 3:
        break
if not found:
    print("all %d ticks match" % checked)
