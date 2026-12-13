# BINDS line handover

Mission: emitted code reaches every object and field vanilla touches (out/coord/v2-line-brief.md).
Slot `rf-slot-binds` (+ `rf-slot-binds2` for work while a ship runs); branches `binds-<topic>-<n>`.
Run dirs: `out/binds/`.

## binds-canaccept-3

- A param of ours with no vanilla arg decodes as null when every vanilla arg is recorded
  (`Names::ours_only`), so CanAcceptItem's `callback: Option<bool>` runs. An enum return needs a
  `ProbeArg` impl (`CanAccept`, `InjureState`), else the vector reads `ours none` and fails.
- `player_flags::get`/`put` read `playerFlags` from an NPC's `Restored` record too, so every flag check
  sees NPC flags (replays judge it).

## Parked

- `binds-itemtruth-1` (local branch, a8abd023c, on 6077a8334): items.json `itemModLinks` and
  `wornOccupation` (ItemDump.cs), loaded by truth/item_mods.rs and mapped in vector/item_mods.rs;
  ItemModConditionContainerFlag.Passes. The C# compiles; the Rust was never compiled, no dump taken.
  Needs an items-only truth run (`RSF_TRUTH_ONLY=items`, clone rust-builds/26139947-binds: remove it
  after) and a truth install through main. TODO(exact): ItemModConditionRefrigeratedTime.
- `binds-oraclecmp-1` (da1d15a70, the strict post compare): held until main says the oracle's posts landed.
- Oracle-side artifacts, with the oracle line: GroundVehicle.GetSpeed ×3 (save flags not applied),
  CCTV_RC.get_skipMoveUpdate ×2 (`rcControls` mutated, though nothing writes it).
- Why hand ports skip the autoprobe vectors: `python3 -I out/binds/skipstatic.py <checkout> [-v]`, then
  `skipshape.py <checkout>` (static, from after7-emitv.log + ledger.json).

## Bench setup (out/coord/porting-workflow-v3.md part 2)

- binds-invokers-2: generated invokers for the engine-free crates (docs/net/PROBES.md § Vectors, last item).
  Resolver and reasons: tools/invokers; decode/encode: crates/rsf-invoke/src/{run,dec}.rs. The arg-name table
  is rsf-vectors/src/arg_names.rs.
- Measure: `out/binds/invoke.sh <slot> <log>` (autoprobe vectors, causes ranked), `evidence.py` (board states),
  `corrupt.py` (negative control: every bent vector must fail).
- Next, ranked over all tagged fns: private fns, env traits (record their calls, so callees compare), then
  private-field types and enums. `rsf_io::vector::run_with` takes plain fn pointers: the `Io` adapter.

## Shipped: binds-argnames-1 (landed, 7d3490f90)

- Vector args carry vanilla's param names. A generated invoker's param that no arg names takes the
  next arg of vanilla's signature that none of ours' names claims, in vanilla's order, after a
  `this`-capable param claims `this` (vector/arg_names.rs; `Cx::named`/`renamed`). Table:
  vector/generated/port_params.rs (5859 tags) from `rsre xref <build> param-names` (tools/rsre/ParamNames.cs)
  + the ledger, via tools/port-params.py. Stored vectors' args are key-sorted, so the order can't
  come from them.
- Overload choice (`vector::fit`): by name first; vanilla's names stand in only when no invoker takes
  the args as they are (AutoTurret.IsAuthed(id) vs (player) regressed otherwise). An id-less `this`
  goes to a by-value receiver (`Invoker::by_value`, `#[methods]`) when the tag has one
  (Item.MoveToContainer's entity ports gave "no this").
- `u64` args: null decodes as 0 (a reference ours carries as an id). `DespawnVars` (Item/DroppedItem
  GetDespawnDuration) decodes from the bench's convars; `MoveOpts` from vanilla's arg names.
- rsf-vectors check: a Mono-oracle (`oracle`) id-less post holds only fields read back; a field it
  lacks is no longer compared as "kept" (MoveToContainer/Insert/ServerInitialize false fails).
- Oracle item-graph vectors (out/binds/itemdef-in, 1893; hand): 1150 pass / 736 skip / 7 fail →
  1858 / 28 / 7 (the 7 are DoItemSlotsConflict, fixed by itemdef-1). CanMoveTo +118,
  GetDespawnDuration +117, Insert +115, MoveToContainer +112, SetParent +102, ServerInitialize +100,
  CanStack +37, IsFull +7. Left: ItemContainer.CanAcceptItem ×28 (ours-only `callback` param).
  vector-check: unchanged (3417 pass), 0 below baseline.
- Regen: `DOTNET_ROLL_FORWARD=Major dotnet tools/rsre/bin/Release/net9.0/rsre.dll xref 26139947
  param-names > out/binds/xref/param-names.tsv`; `… ledger 26139947 --report out/binds/ledger.json`;
  `python3 -I tools/port-params.py --ledger out/binds/ledger.json --names out/binds/xref/param-names.tsv
  --out crates/rsf-vectors/src/generated/port_params.rs` (after new port tags).

## Shipped: binds-itemdef-1 (landed)

- Truth ItemDefinition gains `occupy_slots` (`occupySlots` `ItemSlot` bits) and `mods` (`itemMods` in
  `itemModOrder`, each with its component: truth/item_mods.rs). vector/item_mods.rs maps them to the
  graph's `ModEntry`s: Backpack, Burnable, Compostable, Cookable, FoodSpoiling, SetFrequency, Sound,
  Entity, the container kinds, Wearable (protection from Protections); else `Other`. GDef also gets
  volume, world models, armor insert, compost bait value.
- Gaps (truth extractor): mods on child GameObjects (Cycle, SwitchFlag, conditions, GiveOxygen) have no
  dumped component, so they are `Other` on their own object; `targetWearable` occupation isn't dumped.
- Oracle item-graph vectors (out/binds/itemdef-in, 120 files, 1893 vectors; hand): 1150 pass / 7 fail
  → 1157 / 0. Item.DoItemSlotsConflict 0/7 → 7/7; nothing else moved.

## Shipped: binds-saved-1 (landed)

- Saved fields settable (emit/fields/saved.rs `write`, from `vector::fields::set` after constants):
  value into ours' save, then the type's `Load` from `LOADERS`, then read back (Err names ours' value).
  A value ours already holds passes. Types outside `LOADERS` stay unmodelled, held check included:
  HarborCraneContainerPickup stays out until its net-id gap is ported (handles-3 gotcha).
  `LOADERS` = CargoShip (`events::cargo::load`). Saves are the disk form (cargo lifetime and
  lootRoundsPassed are disk-only). Re-running Load is safe: invokes are keyed (sender, method).
- tools/emit-saved.py emits a `put` per row (`get_or_insert_default` hops). Inputs:
  out/binds/fields/sheet.tsv, out/binds/xref/save-map.tsv. 113 rows; VendingMachine.IsInDeepSeaCached
  dropped (the sheet marks it hand now).
- CargoShip.GetLocalVelocityServer → `currentVelocity` (deployable/sam/velocity.rs): emitted
  ShouldUseCastNoClipChecks reaches it through GetWorldVelocity.
- emit_vectors: `RSF_EMIT_FAILS=1` prints each emitted fail (`EMITTED-FAIL`).
- Oracle rows (out/binds/oracle-in, oracle-s1.log): emitted 92/43/35 → 128/7/35.
  ShouldUseCastNoClipChecks 36 fail → 36 pass. vector-check (vcheck13): 3417 pass, 295 known,
  84 skip, 119 fail-unmodelled, 0 fail, 0 fns below baseline.

### The 43 emitted oracle-row fails (binds-unbound-1, oracle-u4 / oracle-fails.log), by fn and first diff

- BaseEntity.ShouldUseCastNoClipChecks ×36 (vec-near autoprobe#280682718~*), CargoShip: first diff
  `CargoShip.lifetime` vanilla kept, ours 0 (the saved-only fields lifetime, dockCount,
  currentHarborApproachNode, isDoingHarborApproach, lootRoundsPassed weren't settable). With
  setters: `ret` vanilla true, ours false (GetWorldVelocity 0: no CargoShip override). Fixed in saved-1.
  `<isAnimatorVisible>k__BackingField` is still unmodelled on them.
- GroundVehicle.GetSpeed ×3 (passive-gather r2#43237~14, ~4, r2#6663~8): `ret` vanilla 0x3b1ac664 /
  0x3acd71f9, ours 0. Open.
- BasePlayer.IsWounded ×2 (vec-er autoprobe#2858289~3, #2858293~8), ScientistNPC: `ret` vanilla true,
  ours false; pre `<CurrentTutorialAllowance>k__BackingField` unmodelled. Open.
- CCTV_RC.get_skipMoveUpdate ×2 (vec-er autoprobe#3024623~8, auto-emit-ready #3039127~6): `ret`
  vanilla true, ours false; pre `rcControls` unmodelled. Open.

## Shipped: binds-unbound-1 (on binds-items-1 e0a915e02)

- Emitted calls to hand ports (emit/bind/entity.rs): `BaseEntity.SetFlagLocal`, `GetWorldVelocity`,
  `BaseNetworkable.get_IsDestroyed`, `Time.get_timeAsDouble` (`determinism::start::time_as_double`:
  lockstep's frame clock unrounded, else the float time; SimTime's nanoseconds gave ulps off).
- `H::TurretQueue` (emit/bind/turret.rs): AutoTurret work-queue statics, `ObjectWorkQueue.Add` →
  `autoturret::schedule::enqueue`.
- Oracle rows: emitted 28/7/135 → 92/43/35 (StopBeingDemolishable +43, ServerThink +21 via registry).
- emit_vectors ARTEFACTS: StopBeingDemolishable's hand port is the per-frame `placed_timers`.

## Shipped: binds-items-1 (landed)

- Format (docs/net/PROBES.md § Vectors, items; vector/items.rs): `Item`/`ItemContainer` = id-less by-value
  node (`this` when first); `info` = itemid; args `{"item": uid}`, `{"container": uid}`, `{"itemid": n}`.
- Hand: `#[crate::probe::methods]` (crates/rsf-port/src/methods.rs) gives an impl's `#[hit]` methods
  `recv = Type`, so they get an invoker; on all 19 `impl ItemGraph` blocks. vector/item_graph.rs builds
  the graph from the item nodes.
- Emitted: `H::Item(k)`, `H::Def(itemid)`, `H::DefCond` (emit/bind/item.rs); `Ref` args decode
  entity | item | itemid. A by-value `this` is compared with vanilla's post (`Observed::this_node`).
- An item node without `info` is unmodelled (`items::unrecorded`).
- rsf-port's unit tests don't run here (test binary can't load the libstd .so).

## Shipped: binds-handles-1..4

- Field lookup never falls back to another type's registration (vector/fields.rs). Generated
  constants and ctor values (emit/fields/constants.rs, generated/field_paths.rs).
- rsre emit: auto-property accessors bind to backing fields; virtual calls dispatch on the truth chain.
- Handles: `H::Server`, `H::Visibility` (bind/net.rs). TerrainMeta statics, `World.<Seed>`,
  `playerFlags`, GroundVehicle `<Velocity>`, NPCVendingMachine `IsInDeepSeaCached` settable.
- known.txt (passive-gather): 3 Bike BaseVehicle.Save vectors (FixedTime phase).
- Hand-side fails newly running since handles-2: out/binds/hand-fails.txt (CargoPlane.ServerInit ×14
  `baseEntity.pos.x`; BaseNetworkable.OnChildAdded `transform.hasChanged`).
- Left: TimeCachedValue, engineController; ReactiveTarget.EaselId (27), LivestockCorpse.Genes (9);
  `BoatAI._boat` (43: settable only by faking setup).

## Out of scope / blocked

- rigidBody: not recorded in vec-er/near. `BaseEntity.set_OwnerID` (20): pooled net-less entity → H::Obj.
- Saved fields of types without a `Load` port in `LOADERS` (HarborCrane: net-id gap first).

## How to

- Regen fields: `python3 -I tools/emit-fields.py --emit out/emit/scale-emitscale --systems
  out/emit/scale-emitscale/unverified.tsv --xref out/binds/xref --truth out/truth/26139947 --out
  out/binds/fields --paths crates/rsf-server/src/emit/generated/field_paths.rs`
- Regen saved: `python3 -I tools/emit-saved.py --sheet out/binds/fields/sheet.tsv --save-map
  out/binds/xref/save-map.tsv --out crates/rsf-server/src/emit/generated/saved_fields.rs`
- Regen emit: `tools/emit-gen.sh` (needed after any new hand `impl T_X`).
- emit_vectors on one dir: `out/binds/emitv.sh <dir> <log name>`; `RSF_EMIT_FAILS=1` for every emitted fail.
