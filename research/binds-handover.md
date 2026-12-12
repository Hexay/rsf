# BINDS line handover

Mission: emitted code reaches every object and field vanilla touches (out/coord/v2-line-brief.md).
Slot `rf-slot-binds`; branches `binds-<topic>-<n>`. Run dirs: `out/binds/`.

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
