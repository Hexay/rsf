"""Remaining vanilla surface vs `/// port:` tags, by area, with C# line estimates and body traits.

Usage: python3 tp-surface.py [repo] [build] > surface.md
Inputs (all out/, read-only): ledger/<build>.json (current tags), decomp/<build>/index.json (IlSize),
census/<build>.json (vanilla call counts; its pinned status from data/systems.toml), decomp src.
"Called" = vanilla ran it in the 64-min census session; "trivial" = IL <= 12 bytes (getters, setters).
Body traits come from a text scan of the decompile (method located by name, braces balanced).
"""
import collections
import glob
import json
import os
import random
import re
import sys

REPO = sys.argv[1] if len(sys.argv) > 1 else '/srv/agents/work/rustframework'
BUILD = sys.argv[2] if len(sys.argv) > 2 else '26139947'
OUT = f'{REPO}/out'
SRC = f'{OUT}/decomp/{BUILD}/src'
TRIVIAL = 12

AREAS = [  # first match on the type name wins
    ('ai/npc', r'^(Rust\.Ai|AI|.*Brain|.*NPC|HumanNPC|Scientist|.*Animal|BaseNpc|NPC|Scarecrow|.*Sense|.*Navigator|BaseAnimalNPC|.*Agent)'),
    ('vehicles', r'(Vehicle|Mountable|ModularCar|Car|Heli|Minicopter|Boat|Train|Submarine|Horse|Snowmobile|Bike|Wheel|Ridable|Kayak|Balloon|Siege|Ballista|Catapult|Ram)'),
    ('events', r'(CargoShip|CH47|Bradley|PatrolHelicopter|Airdrop|CargoPlane|SupplyDrop|EventSchedule|TriggeredEvent|DeepSea|Event)'),
    ('electricity/io', r'(IOEntity|Electric|Battery|Switch|Power|Wire|Industrial|Conveyor|Fuse|Solar|Turbine|Generator|Sensor|Light|CCTV|Computer|RF)'),
    ('player', r'^(BasePlayer|Player|.*Metabolism|.*Inventory|.*Loot|Team|Relationship|.*Clan)'),
    ('items/craft', r'^(Item|.*ItemMod|ItemMod|ItemCraft|.*Craft|Blueprint|.*Container)'),
    ('combat/weapons', r'(Projectile|HitInfo|Melee|Attack|Weapon|Gun|Explosive|Grenade|Rocket|Damage|Thrown|Flame|Bow|Throw)'),
    ('building/deploy', r'(Building|Construction|Stability|Planner|Deploy|Door|Lock|Box|Storage|Sign|Bed|Sleeping|Oven|Furnace|Decay|Cupboard|Privlidge|Vending|Shop|Trap|Barricade|Wall|Planter|Growable)'),
    ('world/spawn/terrain', r'(Spawn|Terrain|World|Water|Monument|Climate|Weather|Collectible|Ore|Tree|Resource|Puzzle|Dungeon|Map)'),
    ('net/core', r'(Network|Connection|ServerMgr|BaseNetworkable|BaseEntity|Global|Server|ConVar|Console|Rcon|Facepunch|Pool|StringPool|Analytics|Save|Steam)'),
]
TRAITS = {
    'engine': r'\b(Physics\.|GamePhysics\.|Vis\.|Raycast|SphereCast|OverlapSphere|NavMesh|Animator|GetComponent|Rigidbody|Collider\b|Instantiate|transform\.|\.transform\b|Quaternion\.|LookRotation)',
    'async': r'\b(yield return|IEnumerator|async |await |StartCoroutine|Task<)',
    'linq': r'\.(Where|Select|Any|OrderBy|First|ToList|Sum|Count)\s*\(',
    'net': r'\b(ClientRPC|SendNetworkUpdate|Net\.sv|ConsoleNetwork|SendAsSnapshot)',
    'rng': r'\b(Random\.|SeedRandom|UnityEngine\.Random)',
    'invoke': r'\b(Invoke|InvokeRepeating|InvokeRandomized|CancelInvoke)\s*\(',
}


def area(t):
    t0 = t.split('/')[0]
    short = t0.rsplit('.', 1)[-1]
    for name, rx in AREAS:
        if re.search(rx, short) or re.search(rx, t0):
            return name
    return 'other'


def load():
    idx = json.load(open(f'{OUT}/decomp/{BUILD}/index.json'))['Methods']
    led = json.load(open(f'{OUT}/ledger/{BUILD}.json'))
    cen = {m['Key']: m for m in json.load(open(f'{OUT}/census/{BUILD}.json'))['Methods']}
    ported = {k: t['Where'] for t in led['Tags'] for k in t['Keys']}
    return idx, led, cen, ported


FILES = collections.defaultdict(list)


def src_file(ty):
    if not FILES:
        for p in glob.glob(f'{SRC}/Assembly-CSharp/**/*.cs', recursive=True):
            FILES[os.path.basename(p)[:-3]].append(p)
    outer = ty.split('/')[0]
    ns, _, name = outer.rpartition('.')
    for p in FILES.get(name, []):
        if not ns or f'/{ns}/' in p:
            return p
    return None


def body(ty, meth):
    """Decompiled body text of the first method named `meth` in type `ty`'s file, or None."""
    p = src_file(ty)
    if not p:
        return None
    lines = open(p, errors='replace').read().split('\n')
    if meth.startswith(('get_', 'set_')) or meth.startswith('.'):
        return None
    rx = re.compile(r'^\s*(?:\[[^\]]*\]\s*)*(?:(?:public|private|protected|internal|static|override|virtual|'
                    r'sealed|new|unsafe|extern|abstract|async|readonly)\s+)+[\w<>\[\],.? ]+\b' + re.escape(meth) +
                    r'\s*(?:<[^>]*>)?\s*\(')
    for i, l in enumerate(lines):
        if rx.search(l):
            depth, out, opened = 0, [], False
            for l2 in lines[i:]:
                out.append(l2)
                if not opened and '=>' in l2 and l2.rstrip().endswith(';'):
                    return '\n'.join(out)
                depth += l2.count('{') - l2.count('}')
                opened = opened or '{' in l2
                if opened and depth <= 0:
                    return '\n'.join(out)
            return '\n'.join(out)
    return None


def main():
    idx, led, cen, ported = load()
    ac = [m for m in idx if m['Assembly'] == 'Assembly-CSharp' and not m['Generated']]
    rows = []
    for m in ac:
        k = m['Key']
        if m['Type'] == 'ConsoleGen':
            continue  # the convar table: one 270 KB IL initializer, data not logic
        c = cen.get(k)
        st = 'ported' if k in ported else ('pinned' if c and c['Status'] == 'pinned' else 'unported')
        rows.append(dict(key=k, type=m['Type'], il=m['IlSize'], calls=c['Total'] if c else 0, st=st,
                         sys=(c['Systems'][0] if c and c['Systems'] else ''), area=area(m['Type'])))
    print(f"ledger: {led['TagsFound']} tags, {led['Resolved']} resolved, {led['Unresolved']} unresolved; "
          f"{led['PortedMethods']} ported methods of {led['TotalMethods']}\n")

    # C# lines per IL byte, calibrated on bodies found
    random.seed(1)
    sample = random.sample([r for r in rows if r['il'] > TRIVIAL], 1500)
    il_n = ln_n = 0
    for r in sample:
        b = body(r['type'], r['key'].split('::')[1].split('(')[0])
        if b:
            il_n += r['il']
            ln_n += b.count('\n') + 1
    lpb = ln_n / il_n
    print(f'C# lines per IL byte: {lpb:.4f} (from {ln_n} lines / {il_n} IL bytes of sampled bodies)\n')

    def agg(rs):
        return len(rs), sum(r['il'] for r in rs)

    print('| set | methods | IL KB | est C# kLOC |\n|---|---|---|---|')
    sets = [
        ('Assembly-CSharp, non-generated', rows),
        ('  ported (tag resolves)', [r for r in rows if r['st'] == 'ported']),
        ('vanilla-called (census)', [r for r in rows if r['calls']]),
        ('  called + ported', [r for r in rows if r['calls'] and r['st'] == 'ported']),
        ('  called + pinned', [r for r in rows if r['calls'] and r['st'] == 'pinned']),
        ('  called + unported', [r for r in rows if r['calls'] and r['st'] == 'unported']),
        (f'    of which non-trivial (IL > {TRIVIAL})', [r for r in rows if r['calls'] and r['st'] == 'unported' and r['il'] > TRIVIAL]),
        ('not called, unported, IL > 12', [r for r in rows if not r['calls'] and r['st'] != 'ported' and r['il'] > TRIVIAL]),
    ]
    for name, rs in sets:
        n, il = agg(rs)
        print(f'| {name} | {n} | {il / 1000:.0f} | {il * lpb / 1000:.1f} |')

    print('\n| area | called | called ported | % | called unported non-trivial | IL KB | est C# kLOC | top unported types |')
    print('|---|---|---|---|---|---|---|---|')
    by = collections.defaultdict(list)
    for r in rows:
        if r['calls']:
            by[r['area']].append(r)
    for a, rs in sorted(by.items(), key=lambda kv: -sum(r['il'] for r in kv[1] if r['st'] == 'unported')):
        p = sum(1 for r in rs if r['st'] == 'ported')
        un = [r for r in rs if r['st'] == 'unported' and r['il'] > TRIVIAL]
        il = sum(r['il'] for r in un)
        tt = collections.Counter()
        for r in un:
            tt[r['type'].split('/')[0].rsplit('.', 1)[-1]] += r['il']
        top = ', '.join(t for t, _ in tt.most_common(4))
        print(f'| {a} | {len(rs)} | {p} | {100 * p // len(rs)} | {len(un)} | {il / 1000:.0f} | {il * lpb / 1000:.1f} | {top} |')

    # body traits of called, unported, non-trivial methods
    un = [r for r in rows if r['calls'] and r['st'] == 'unported' and r['il'] > TRIVIAL]
    tc = collections.Counter()
    found = 0
    il_mech = il_found = 0
    for r in un:
        b = body(r['type'], r['key'].split('::')[1].split('(')[0])
        if not b:
            continue
        found += 1
        il_found += r['il']
        ts = {t for t, rx in TRAITS.items() if re.search(rx, b)}
        for t in ts:
            tc[t] += 1
        if not ts & {'engine', 'async', 'linq'}:
            tc['mechanical'] += 1
            il_mech += r['il']
    print(f'\nbody traits, called unported non-trivial: {found} bodies located of {len(un)}')
    for t, n in tc.most_common():
        print(f'- {t}: {n} ({100 * n // found}%)')
    print(f'- mechanical IL share: {100 * il_mech // max(il_found, 1)}%')


if __name__ == '__main__':
    main()
