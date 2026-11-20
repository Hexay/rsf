# Port harness: killed-node ids, auto-property fields (harness5, 2026-11-20)

Branch `fix-harness5` from origin/fix-harness4 (f8d404de). Base: research/harness4-handover.md,
PROBES.md § Vectors.

## Gap 1: killed nodes (`"id": null` in post)

- Source fix: tools/tap ProbeState.Id. The entry snapshot keeps each node's net id (`Call.Ids`, by
  reference); the exit snapshot writes it for a node whose `net` Kill dropped (also a part's `host`).
  Checked by a capture (`out/harness5/cap-sentry`, sentry-target, 700 frames): every killed post node
  carries its id (BaseMelee 4031/4040, GrenadeWeapon 4033/4042). Id-less `destroyed` nodes left are
  ScarecrowNPCs already dead before the call (id-less in pre too): not kills, compared as nothing.
- Old captures, two paths (rule: crates/rsf-vectors/src/killed.rs header):
  - `replay vectors` on a raw probe.jsonl: post re-walks pre's nodes first, in order, so a null id
    takes the id of the pre node at its position (extract.rs `diff`). Exact.
  - Stored vectors (post is a diff, positions gone): `format::load` → `killed::pair`: same type,
    every candidate (pre node with an id and no post node) died, none of the type was dead before,
    diff order consistent with pre order. Else `check` skips "killed node without id: T". This is
    what the checked-in data relies on; no recapture was needed (data unchanged).
- `compare`'s id-less `this` lookup skips destroyed post nodes (a pre-dead target could stand in).

## Kill vectors in the data (all checked in vectors are 26139947 captures)

12 vectors hold a destroyed post node. 6 are in-call kills (sentry-target AutoTurret.TargetTick ×2,
RunScheduledTick ×2; cap-turret-target UpdateAutoTurretTick.RunJob ×2: the scarecrow target's held
BaseMelee + GrenadeWeapon die): all pair (tests/killed.rs uses #112303's shape), but all still skip
before the compare, on unrelated missing setters (`pre NPCAutoTurret.aimCone`, `AutoTurret.AttachedWeapon:
not settable`). The other 6 (HasTarget/TurretThink ×4 pass, TargetInfo.IsValid ×2 skip `this.entity:
null`, SetTarget/TargetScan/ScanQueue) only hold targets dead before the call. So 0 new fails, 0 new
known entries; vectors unchanged at `591 pass, 109 known, 242 skip, 0 fail`.

Pending elsewhere: npc55's uncommitted metal-detector capture (rf-npc3 worktree) has known `M2` =
this gap (SpawnSources metal-detector#3, a lone MetalDetectorSource killed): `killed::pair` pairs it,
so M2 can go when it lands on top of this. Its `M1` cites "bench has no physics": harness4 keeps
colliders now, recheck.

## Next (turret kill vectors as real checks)

Sentry targeting (`clocks::sentry`) has no `watch::Field` setters: TargetTick reads ~15 NPCAutoTurret
fields (aimCone, sightRange = prefab constants → read-only fields; gunAimPitchOrTotalRotLS,
gunAimYawRotLS, lastTargetAimOffset, nextVisCheck, numConsecutiveMisses, target, targetVisible,
unHostileTime, currentAmmoGravity, rotateMode → `Brain` setters in autoturret/vector.rs), then needs
an invoker over ours' sentry tick, whose kill path is FireGun → damage → NPC death. ~1–2 days;
unlocks ~100 skipped turret vectors (42 aimCone, 29+11 authDirty, 16 AttachedWeapon).

## Gap 2: auto-property backing fields

rsre `MethodFacts.IsAutoBacking`: a `<X>k__BackingField` whose `get_X` is only `ldarg.0; ldfld; ret`
(static: `ldsfld; ret`) counts as a field (it was dropped as compiler-generated); test
PacketTests.AutoPropertyBackingFieldsCount. Packets regenerated into a scratch repo
(`out/harness5/prepo/out/packets/26139947`, `rsre packet --repo`; shared out/packets untouched);
`data/vector-probes/server/metal-detector.toml` generated from them.
vs npc55's hand-written data/vector-probes/metal-detector.toml (rf-npc3, uncommitted): every key it
has is there (both backing fields, radius, sources, statics, rng, clock, save), plus more state/statics.
One difference: SpawnSources `invokes` — hand-written true, generated false (its closure has no
Invoke call; only Kill's cascade, beyond the closure, drops the Timeout invoke, and a killed node's
invokes aren't compared). So equivalent except the hand file also checks a surviving source kept
its pending Timeout.

## Runs

Vectors (local, `REMOTE_SLOTS=0`): `591 pass, 109 known, 242 skip, 0 fail`, plain and
`RSF_VECTORS_SHUFFLE=7`. Clippy 13-package set clean; porttags lint 0 missing; rsf-vectors tests
pass; rsre PacketTests 8/9 (`ParsesSystemsSubset` fails on master too). No live server code changed:
no regress run. fix-harness4 not on master yet at push: merge origin/master when it lands.

out/harness5/{base,all1}.log (vectors, `RSF_VECTORS_ALL=1`), cap-sentry(.log), vec-sentry (not
installed into data), clippy.log, shuffle.log. Clone 26139947-harness5 removed. TAP_BIN
out/tap-bin/harness5.

## Files read

tools/tap/src/ProbeState.cs (Node/Snapshot), ProbeTap.cs:140-246 (pre/post), ProbeValue.cs:169 (net id
→ null after Kill); crates/rsf-vectors/src/{check,extract,format,run,save}.rs; rsf-server
vector/scope.rs:191 observe (destroyed = not in world), vector/fields.rs (setter registry),
autoturret/vector.rs, autoturret/mod.rs:26 Brain; tools/rsre/Packet/{MethodFacts,FieldFacts}.cs,
IlHasher.cs:25 IsGenerated; tools/replay/src/probes_vectors.rs.
