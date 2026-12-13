# BINDS line handover

Mission: emitted code reaches every object and field vanilla touches (out/coord/v2-line-brief.md).
Slot `rf-slot-binds`; branches `binds-<topic>-<n>`. Run dirs: `out/binds/`.

## Shipped: binds-handles-4 (on binds-handles-3 c5d10597a)

- GroundVehicle `<Velocity>k__BackingField` settable (vehicle/velocity_vector.rs, shares rigidBody's setter).
- NPCVendingMachine `IsInDeepSeaCached` readable (emit/fields/other_misc.rs: `in_deep_sea(position)`);
  set only accepts the value ours computes (else unmodelled).
- tools/emit-fields.py `truth_constants`: every serialized entity field no chain type writes past a ctor
  becomes a constant row (field_paths.rs, ~20.7K rows).
- watch/player.rs: `<LastNoisePosition>`, `lastNoiseTime`, `lastWoundedStartTime`.
- known.txt (passive-gather): 3 Bike BaseVehicle.Save vectors, cause baseEntity.time (exactness line);
  remove when that lands.
- Oracle input rows (out/binds/oracle-in.log, 11 oracle vector files, not in the bench): emitted 28/7/135.
  Fails: BasePlayer.IsWounded 2, CCTV_RC.get_skipMoveUpdate 2, GroundVehicle.GetSpeed 3. Top skips:
  emit-unbound SetFlagLocal (43, StopBeingDemolishable), GetWorldVelocity (36), `<IsDestroyed>` path (21,
  AutoTurret.ServerThink); pre `hasUprightCollider` not settable (9).
- Numbers (merged origin/master f01784d7a): vector-check 3066 pass / 84 skip / 87 fail-unmodelled on the
  581 baseline fns, 0 below baseline. Left: TimeCachedValue, engineController (no row needs them);
  ReactiveTarget.EaselId (27), LivestockCorpse.Genes (9).
- Next: Item handles (H for Item + ItemDefinition; hand arg decoder; emitted Ref args → Items).

## Shipped: binds-handles-3 (on binds-handles-2 862da4dcd)

- Oracle fail-unmodelled rows (out/oracle/fails.md), by calls:
  - BasePlayer.IsWounded/IsSleeping/IsSpectating (46.5M): the row names `CurrentTutorialAllowance`,
    but the cause is `playerFlags`: a node's save holds the disk form (no Wounded, Connected, …), the live
    flags are only the `playerFlags` field, which had no entry. Now settable (watch/player.rs).
  - AutoTurret.ServerThink (405K): `nextAmmoCheckTime` (a double) registered on the turret Brain.
  - GroundVehicle.GetSpeed (2.5M, `<Velocity>k__BackingField`): not done. Vanilla caches Velocity in
    VehicleFixedUpdate; ours derives it live (vehicle/hurt_tick.rs speed); a setter means writing Track's
    velocity. NPCVendingMachine.HourCheck (`IsInDeepSeaCached`): ours folds it into pricing at load.
- ResourceDeposit: `World.<Seed>` settable (vector/statics.rs); scope restores size and seed.
- Saved fields: `rsre xref save-map` (tools/rsre/SaveMap.cs: `info.msg.sub.f = this.field` copies, 254
  rows) → tools/emit-saved.py → generated/saved_fields.rs (114 of 358 todo saved fields) →
  emit/fields/saved.rs reads them from ours' save (probe muted). Read only: a pre value comes in with the
  node's save. Gotcha: answering `set` from it unmasked HarborCraneContainerPickup.ReplenishContainers'
  net-id gap (fail-unmodelled on `maxTargetHeight` → plain fail), so `set` doesn't consult it.
- emit_vectors: `RSF_EMIT_HAND_FAILS=1` prints each hand-side fail.
- Numbers (merged with origin/master 7dfb93bf8): vector-check 3064 pass / 84 skip / 0 fail, 0 fns below
  baseline 09fc1707 (2775 pass / 404 skip). emit_vectors emitted 1091/50/1559: World.get_Seed +2 passes;
  TrainEngine.get_LightsAreOn and BaseVehicle.OnServerSleep −2 each, from master's `baseTrain.time =
  fixed_time` (entity/save.rs), not this branch (fail alone, no field of ours in their pre).
- Not done: TimeCachedValue store, engineController (no vectors in vec-er/near skip on them).

### Hand-side fails newly running since handles-2 (for the translator)

out/binds/hand-fails.txt has all 104 hand fails. The 15 found by pre field (fn, vector, first diff):
- CargoPlane.ServerInit ×14 (TerrainMeta now set): `baseEntity.pos.x` (ours 1800.3635 every time, vanilla
  drawn). Vectors autoprobe#219115859, 219273095, 90799205, 91008661, 236248771, 242457773, 264609477,
  264737614, 277842979, 345157656, 363442784, 364569776, 364742470, 379480675.
- BaseNetworkable.OnChildAdded autoprobe#2894657 (BaseMelee.flags now set): `BasePlayer.transform.hasChanged`.
- The other 3: BaseMelee subclasses under another node type; not traced.

## Shipped: binds-handles-2 (on binds-handles-1 5779052ab)

- TerrainMeta statics settable: the vector's `World.Size` when it reproduces Position/Size/OneOverSize
  bit-exact (`emit/fields/other_world.rs set_world_size`); `vector/scope.rs` restores the bench's.
- `flags_port::write_raw`: an entity with no flag holder (a held BaseMelee) gets `BaseFlags` on its first
  write (the lock/door/junkpile pattern), so `flags` is settable on it.
- Boats' `timeSinceLastAIUpdate` reads as a TimeSince (`Time.time - last`). Still held: a brainless
  boat's spawn-time stamp isn't kept; a setter only turned its skips into fails on that field (tried).
- rsre: the virtual-dispatch override scan includes property accessors (`get_IsNpc` was missed).
  Override bodies added to data/emit/extra-fns.txt: StartHealth (BaseCombatEntity, BasePet,
  BaseVehicleModule, HumanNPC, ModularCar, ScarecrowNPC), get_IsNpc (BaseNpc, RidableHorse,
  SimpleShark, WildlifeHazard). Emit set 1119 fns; 61 dispatch members.
- Gone from skip reasons: TerrainMeta statics (82), BaseMelee.flags (38), StartHealth (23), get_IsNpc (20).
- emit_vectors emitted: 1015/47/1638 → 1093/46/1561 (pass/fail/skip). Server bench unchanged (2964, 0 fail,
  0 fns below baseline). Logs: out/binds/after2-emitv.log, out/binds/vcheck2/.
- Left: `BoatAI._boat` (43): ours nulls it until SetupAI's setup ran; settable only by faking setup.
  `timeSinceLastAIUpdate` on brainless boats (65).

## Shipped: binds-handles-1 (base origin/master 0b2b182f7)

- Field lookup (`vector/fields.rs`): a path no registration reads on `e` no longer falls back to
  another type's registration. Restore treats it as unmodelled and the run goes on; that removed the
  HasBrain pre / pitchClamp / allowedContents skips. `vector/scope.rs read_fields`: such a path reads
  null only where vanilla's post wrote null (destroyed container items, io-liquid#79/88/95).
- Generated constants (`emit/fields/constants.rs` + `generated/field_paths.rs`, from
  `tools/emit-fields.py --paths`):
  - `CONSTANTS`: (type, field) never written past a ctor; value = prefab truth (`PrefabInfo.consts`).
  - `CTOR`: the ctor's literal per class (`rsre xref <build> ctor-values`, tools/rsre/CtorValues.cs);
    most-derived chain class wins.
  - Both answer only where no hand registration reads the entity.
- rsre emit (`tools/rsre/Emit`):
  - Auto-property accessors with no routed body bind to their backing field (`AutoAccessor`, wrapped
    in `Core::routed`, CORE.md probe record).
  - Virtual calls on an entity dispatch on its truth chain (`EcsCx::dispatch`, `FieldBind.Virtual`) to
    the override's clean emitted body; an override without one stays unbound. 55 members.
- Handles: `H::Server` (`Net.sv`), `H::Visibility` (`sv.visibility`); `bind/net.rs`.
- emit-fields.py registry parser: macro bodies building `Field {`/`Static {` found transitively; block
  ends by bracket balance; `"p" as id` entries. Superset of the old parser (+79 paths, +11 statics).

## Numbers (binds-handles-1)

- vector-check (server bench) vs master 0b2b182f baseline: pass 2775 → 2964, skip 404 → 199, 0 fail,
  0 fns below baseline. Log: out/binds/vcheck/server.log.
- emit_vectors (vec-er + vec-near, `RSF_EMIT_SKIPS=400`): emitted 1015 pass / 47 fail / 1638 skip.
  No master run with skip reasons exists; the server-bench delta is the before/after.
  Log: out/binds/after-emitv.log.
- Field sheet (out/binds/fields/sheet.tsv) `gen` column: ~900 → 1256 across groups.

## Skip reasons after binds-handles-1 (after-emitv.log; handles-2 cleared those it lists above)

- `RHIB.timeSinceLastAIUpdate` not settable (61), `BoatAI._boat` (35), `BaseMelee.flags` (38).
- `RustNavMeshAgent._agentTypeRadius`: no Gen2 brain (47).
- statics `TerrainMeta.<OneOverSize|Position|Size>k__BackingField` not settable (34/32/16): the
  accessor now binds; the static needs a setter in `watch::Static` (terrain).
- Unbound: `NPCPlayer.EquipWeapon` (27), `RidableHorse.GetCurrentSpeed` (24),
  `BaseCombatEntity.StartHealth` override with no emitted body (23), `BasePlayer.GetHeldEntity` (21),
  `BaseEntity.get_IsNpc` (20: its body isn't clean, so no dispatch generated), `ObjectWorkQueue`1`.

## Out of scope / blocked

- ItemMod (141): vectors record args `{}` (no Item): probe gap, not binds.
- rigidBody: not recorded in vec-er/near. `BaseEntity.set_OwnerID` (20): pooled net-less entity → H::Obj.
- `saved` kind: a generated entry needs a Save field→proto map. TODO.
- TimeCachedValue / ResourceDeposit object store, engineController: next.

## How to

- Regen fields: `python3 -I tools/emit-fields.py --emit out/emit/scale-emitscale --systems
  out/emit/scale-emitscale/unverified.tsv --xref out/binds/xref --truth out/truth/26139947 --out
  out/binds/fields --paths crates/rsf-server/src/emit/generated/field_paths.rs`
  (xref dir needs all.reads, all.writes, components.txt, ctor-values.tsv).
- Regen emit: `tools/emit-gen.sh` (needed after any new hand `impl T_X`).
- emit_vectors: `RSF_EMIT_SKIPS=400 RSF_EMIT_DIRS="out/autoprobe/vec-er out/autoprobe/vec-near"
  tools/locked.sh build nice -n 10 cargo test -j 4 --profile sim -p rsf-server --features emit
  --test emit_vectors -- --nocapture`.
