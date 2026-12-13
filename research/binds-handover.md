# BINDS line handover

Mission: emitted code reaches every object and field vanilla touches (out/coord/v2-line-brief.md).
Slot `rf-slot-binds`; branches `binds-<topic>-<n>`. Run dirs: `out/binds/`.

## Shipped: binds-unbound-1 (on binds-items-1 e0a915e02)

- Emitted calls to hand ports (emit/bind/entity.rs): `BaseEntity.SetFlagLocal`, `GetWorldVelocity`
  (both non-virtual), `BaseNetworkable.get_IsDestroyed` (was an unregistered member path),
  `Time.get_timeAsDouble` (`determinism::start::time_as_double`: lockstep's frame clock unrounded, else
  the float time; SimTime's nanoseconds gave nextAmmoCheckTime ulps off).
- `H::TurretQueue` (emit/bind/turret.rs): `AutoTurret.updateTurretTick` / `updateAutoTurretAmmoQueue`
  statics, `ObjectWorkQueue<AutoTurret>.Add` → `autoturret::schedule::enqueue` (ServerThink's hand port
  uses it too).
- Oracle rows (out/binds/oracle-in, same 11 files): emitted 28/7/135 → 92/43/35. StopBeingDemolishable
  0 → 43, AutoTurret.ServerThink 0 → 21 (via registry). ShouldUseCastNoClipChecks 36 skip → 36
  fail-unmodelled: the CargoShip node has no save, and `lifetime`/`dockCount`/`currentHarborApproachNode`
  are saved-only fields (read from ours' save, never set). Next: saved fields settable (set → ours' save
  proto → the type's load), which the handles-3 gotcha (HarborCrane net ids) must survive.
- emit_vectors ARTEFACTS: StopBeingDemolishable's hand port is the per-frame timer system
  (building/block.rs `placed_timers`), so its 43 hand fails are the invoker's, not a port bug.

## Shipped: binds-items-1 (on binds-handles-4, landed 0f924d42e)

- Format (docs/net/PROBES.md § Vectors, items; vector/items.rs): `Item`/`ItemContainer` = id-less by-value
  node (`this` when first); `info` = itemid; args `{"item": uid}`, `{"container": uid}`, `{"itemid": n}`.
  The oracle line builds Item args to this (its handover: "once binds has an Item invoker").
- Hand: `#[crate::probe::methods]` on an impl (crates/rsf-port/src/methods.rs) gives its `#[hit]` methods
  `recv = Type`; a `&self`/`&mut self` method then gets an invoker (receiver decoded as `this`, a `&mut`
  one put back). On all 19 `impl ItemGraph` blocks (~200 Item/ItemContainer/ItemMod ports).
  vector/item_graph.rs: the graph from the item nodes (defs from truth by `info`; TODO: mods, slots,
  volume), `ItemRef`/`ContainerRef` params (the arg, else `this` once), `this` put back.
- Emitted: `H::Item(k)` (fields in `EcsCx::items`, as `H::Obj`'s), `H::Def(itemid)`, `H::DefCond`
  (emit/bind/item.rs); `Ref` args decode entity | item | itemid (`harness::RefArg`);
  `Item.get_hasCondition` emitted (extra-fns).
- A by-value `this` (H::Obj, H::Item, the hand graph) is now compared with vanilla's post
  (`Observed::this_node`, never filled before: emitted Item/ItemContainer SetFlag "passes" were
  unchecked). A tampered post flag fails both sides (out/binds/items-neg).
- An item node without `info`: the run is unmodelled on it (`items::unrecorded`); the hand side's
  missing def panics → fail-unmodelled, the emitted side skips (unbound).
- Numbers: oracle Item rows (out/binds/items-in, 13 files): hand 0/0/77 → 46 pass / 31 fail-unmodelled
  (all get_conditionNormalized: `Item.info` not recorded); emitted 46/0/31, now compared. Bench has no
  Item vectors: vector-check unchanged (3066 pass / 84 skip), 0 fns below baseline. Full emit_vectors
  (88 suites, out/binds/items-full.log): no fail from the `this` compare.
- rsf-port's unit tests don't run here (test binary can't load the libstd .so); build + vectors prove it.

## Shipped: binds-handles-4 (on binds-handles-3 c5d10597a)

- GroundVehicle `<Velocity>k__BackingField` settable (vehicle/velocity_vector.rs, shares rigidBody's setter).
- NPCVendingMachine `IsInDeepSeaCached` readable (emit/fields/other_misc.rs: `in_deep_sea(position)`);
  set only accepts the value ours computes (else unmodelled).
- tools/emit-fields.py `truth_constants`: every serialized entity field no chain type writes past a ctor
  becomes a constant row (field_paths.rs, ~20.7K rows).
- watch/player.rs: `<LastNoisePosition>`, `lastNoiseTime`, `lastWoundedStartTime`.
- known.txt (passive-gather): 3 Bike BaseVehicle.Save vectors, FixedTime phase (exact-traintime-1's cause).
- Oracle input rows (out/binds/oracle-in.log, 11 files): emitted 28/7/135. Fails: BasePlayer.IsWounded 2,
  CCTV_RC.get_skipMoveUpdate 2, GroundVehicle.GetSpeed 3. Top skips: emit-unbound SetFlagLocal (43,
  StopBeingDemolishable), GetWorldVelocity (36), `<IsDestroyed>` path (21, AutoTurret.ServerThink); pre
  `hasUprightCollider` not settable (9).
- Left: TimeCachedValue, engineController (no row needs them); ReactiveTarget.EaselId (27),
  LivestockCorpse.Genes (9).

## Shipped: binds-handles-3 (on binds-handles-2 862da4dcd)

- `playerFlags` settable (watch/player.rs): a node's save holds the disk form; the live flags are only
  this field (IsWounded/IsSleeping/IsSpectating rows). AutoTurret `nextAmmoCheckTime` on the Brain.
- ResourceDeposit: `World.<Seed>` settable (vector/statics.rs); scope restores size and seed.
- Saved fields: `rsre xref save-map` (tools/rsre/SaveMap.cs, 254 rows) → tools/emit-saved.py →
  generated/saved_fields.rs → emit/fields/saved.rs reads them from ours' save (probe muted). Read only.
  Gotcha: answering `set` from it unmasked HarborCraneContainerPickup.ReplenishContainers' net-id gap,
  so `set` doesn't consult it.
- emit_vectors: `RSF_EMIT_HAND_FAILS=1` prints each hand-side fail.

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
  Override bodies in data/emit/extra-fns.txt: StartHealth, get_IsNpc overrides.
- Left: `BoatAI._boat` (43): ours nulls it until SetupAI's setup ran; settable only by faking setup.

## Shipped: binds-handles-1 (base origin/master 0b2b182f7)

- Field lookup (`vector/fields.rs`): a path no registration reads on `e` no longer falls back to
  another type's registration. Restore treats it as unmodelled and the run goes on. `vector/scope.rs
  read_fields`: such a path reads null only where vanilla's post wrote null.
- Generated constants (`emit/fields/constants.rs` + `generated/field_paths.rs`, from
  `tools/emit-fields.py --paths`): `CONSTANTS` (never written past a ctor; prefab truth) and `CTOR` (the
  ctor's literal, `rsre xref <build> ctor-values`); both answer only where no hand registration reads.
- rsre emit: auto-property accessors bind to their backing field (`AutoAccessor`); virtual calls on an
  entity dispatch on its truth chain (`EcsCx::dispatch`, `FieldBind.Virtual`).
- Handles: `H::Server` (`Net.sv`), `H::Visibility` (`sv.visibility`); `bind/net.rs`.

## Out of scope / blocked

- ItemMod vectors: the probe records args `{}` (no Item); the oracle line now has a format to build to.
- rigidBody: not recorded in vec-er/near. `BaseEntity.set_OwnerID` (20): pooled net-less entity → H::Obj.
- `saved` kind: generated entries read only (see handles-3).

## How to

- Regen fields: `python3 -I tools/emit-fields.py --emit out/emit/scale-emitscale --systems
  out/emit/scale-emitscale/unverified.tsv --xref out/binds/xref --truth out/truth/26139947 --out
  out/binds/fields --paths crates/rsf-server/src/emit/generated/field_paths.rs`
  (xref dir needs all.reads, all.writes, components.txt, ctor-values.tsv).
- Regen emit: `tools/emit-gen.sh` (needed after any new hand `impl T_X`).
- emit_vectors on one dir: `out/binds/emitv.sh <dir> <log name>` (summary + top skips + hand fails).
