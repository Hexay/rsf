# Network position interpolation on the client (IL2CPP 26140533)

Which network entities vanilla's client interpolates, and with which parameters. Read from
`GameAssembly.dll` via `tools/il2cpp` plus raw disassembly. Paraphrased, no decompiled code.
**V** = verified in the binary, **I** = inferred. VAs are 26140533. Ported in
`crates/rsf-game/src/net/lerp/`.

## Method (obfuscation)

Assembly-CSharp names are hashed, and the obfuscator adds decoy methods: clones of real bodies
with other fields or constants, including decoy virtuals with mirrored overrides (e.g. slots
768/890 next to the real delay at 1001). So nothing here rests on a name alone:

- A vtable call `[klass + 0x138 + 16·n]` is slot n. The inspector's `X__VTable` struct (types
  header) lists slot n at line `struct start + 1 + n`, named after the implementing method.
  Checked on slots 300, 805 and 1001 against call sites.
- A class that defines a method with the slot's hashed name overrides it. Identical bodies are
  folded, so one VA carries many names; read the body at the VA.
- Interface calls go through the interface's offset in the class's interface table. BaseEntity's
  `IPosLerpTarget` block starts at slot 274 and its `ILerpInfo` block at 281. Evidence: the real
  `DoCycle` uses `IPosLerpTarget[6]` and `[2]` as the position and rotation setters, and those are
  slots 280 and 276. They duplicate the class virtuals 1012 and 547, which the snap path of
  `OnPositionUpdate` calls directly. `ILerpInfo[2]` is slot 283, which duplicates 1001 (delay). **V**
- The `PositionLerp` / `Interpolator<TransformSnapshot>` code is shared with the server
  (`task rsre -- show 26139947 PositionLerp::` / `Interpolator`1::`). The client type is
  `%4029f563`: its ctor (0x182310990) has the `enabled = true`, `Interpolator(32)` and 4×
  `float.MaxValue` signature. **V**

## 1. Who interpolates: `BaseEntity.OnPositionUpdate` (0x1838517b0)

Callers: the client's EntityPosition handlers and `BaseEntity` snapshot load. Its arguments are
`(pos, eulerDegrees, serverTime)`. **V**

- `rot = Euler(eulerDegrees)`. If **slot 300** (the lerp predicate) is false, or the lerp
  convar (static byte +0x89 of the convar class) is off, it places the pose: the position setter
  (slot 1012), the rotation setter (slot 547), plus two bookkeeping calls. **V**
- Otherwise: if there is no `positionLerp` yet (BaseEntity +0xE0), it sets `transform.local*`
  to the pose. `StartLerp(serverTime)` (0x1838693f0) then pulls a `PositionLerp` from the pool on
  first use and initializes it enabled. If it exists but was disabled, it calls
  `SnapTo(current localPosition/Rotation, serverTime − 0.1)` and re-enables it. Then comes
  `Snapshot(pos, rot, serverTime)`. **V**

### Slot 300 (`%08095f00`): the predicate

| Class (+ subclasses) | Result | VA |
|---|---|---|
| BaseEntity | `!slot805() && syncPosition (+0x1B9) && parentBone (+0x1CC) == 0` | 0x1837a3dc0 **V** |
| BasePlayer | `!IsDead && (ServerFall 0x40000 \|\| (!IsLocalPlayer && !Sleeping 0x10 && !Incapacitated 0x80000))` (playerFlags +0x6E0; no syncPosition check) | 0x184053b40 **V** |
| TreeEntity, BushEntity, CollectibleEntity, BuildingBlock | false | 0x180ceadf0 **V** |
| VineMountable, DiveSiteBuoy, FreeableLootContainer, JunkPileWater | true | 0x180e21770 **V** |
| WildlifeHazard | its bool at +0x308 | 0x185886510 (field not named) |

- Slot 805 (`%1d919611`) is false on BaseEntity. PooltableMountable and ThrownBoomerang override it
  for client-simulated cases, which are not ported. **V**
- IsDead is slot 1191 (BaseCombatEntity, `lifestate == 1`). IsLocalPlayer is 0x183e8c950. **V**
- Field offsets come from the `BaseEntity__Fields` layout: `positionLerp` +0xE0, `enableSaving`
  +0x1B8, `syncPosition` +0x1B9, `flags` +0x1C8, `parentBone` +0x1CC. The last two match the
  server's field order `flags, parentBone, OwnerID…`. **V** (layout), **I** (parentBone name)
- Subclass families come from `X__Fields { Parent__Fields _; }` chains in the types header:
  VineSwingingTree→TreeEntity, BoatBuildingBlock→BuildingBlock, GhostShip→JunkPileWater.
  BasePlayer covers NPCPlayer, ScientistNPC, HumanNPC, ScarecrowNPC, TunnelDweller, the
  shopkeepers and vendors, and the pets. **V**

So Gen2 animals (`BaseNPC2`, no override), old animals (`BaseAnimalNPC`), vehicles and other
moving entities lerp iff their prefab has `syncPosition` and no bone parent. Players and every
BasePlayer NPC lerp by the player rule. **V** (for the code; per-prefab `syncPosition` is read
from the install at runtime)

## 2. Parameters (`ILerpInfo` / `IPosLerpTarget` → BaseEntity class virtuals)

Each getter goes through a helper of type `%60af84ef`. When there is a local player and its
playerFlags have neither IsDeveloper (0x80) nor IsAdmin (0x4), the helper returns a constant.
Otherwise it returns a convar static. **V**

| Getter | Slot | BaseEntity | Non-admin value | Overrides |
|---|---|---|---|---|
| GetInterpolationDelay(type) | 1001 | 0x18387e130: `0` if bool +0xB8, else `max(0, helper)` (0x186acca40) | **0.1** | ModularCar, Bike (0x181d896d0): `0.5×` for type 1 = **0.05**; F15 (0x181020d90): 1.0; Ragdoll forwards to its entity |
| GetInterpolationSmoothing | 1052 | 0x18388a9f0: `max(0, helper)` (0x186ac85e0) | **0.1** | Ragdoll (forwards) |
| GetExtrapolationTime | 453 | 0x1837d6200: `max(0, helper)` (0x186acd190) | **1.0** | BasePlayer, BaseNpc, HackableLockedCrate: clamp to [0, 0.1] (0x183e4d840); ExcavatorArm, MountedWeapon, TimedExplosive (+13 subclasses), AttackHelicopterTurret: 0; F15: 2.0; SatelliteCrash: from its own fields (not ported) |
| GetInterpolationInertia | 739 | 0x183828db0: `max(0, helper)` (0x186acc210) | **0** | none |

**V**. `PositionLerp` (and NPCAnimController's montage delay) pass type 1, the server source's
`LerpType.Position`. The admin/developer convar values are not read. The bool at +0xB8 that
zeroes the delay is not named.

## 3. The algorithm (shared code, ported literally)

- `Snapshot`: the per-lerp windowed minimum of `clientNow − serverTime` (4 windows of 4
  snapshots) sets the **static** `TimeOffset`. A snapshot is stamped `serverTime + TimeOffset`,
  and anything older than `stamp − (delay + smoothing + 1)` is culled.
- `DoCycle` each frame (`Time.time`): `Query(now, delay, extrapolation, smoothing)`:
  - The window ends are `next = min(now − delay, last)` and `prev = next − smoothing`, each read
    by unclamped lerp of the surrounding snapshots.
  - The shown tick is `now − delay − smoothing/2` on the prev→next line, extrapolated at most
    `extrapolation` past `next`. Beyond that it holds `next`.
  - While extrapolating, the result is blended from the shown pose by
    `dt / (extrapolatedTime/extrapolation × smoothing)`.
  - After 10 s without a snapshot, `LerpIdleDisable` turns the lerp off until the next update.
- Inertia is 0, so it has no effect.
- Snapshot load also calls `OnPositionUpdate` with `BaseEntity.time`, but is skipped while the
  lerp is enabled (0x18387ea80). The port feeds every snapshot. **I** (the skipped branch was not
  followed)

## Port (rsf-game)

- `net/lerp/rule.rs`: `LerpClass` comes from the prefab root's first MonoBehaviour with a
  `syncPosition` field (class name + flag), with the class tables above. `player_lerps` is the
  BasePlayer rule.
- `net/lerp/position.rs`: `PositionLerp`, `Query` and `DoCycle`. `net/lerp/mod.rs`:
  `OnPositionUpdate` (`apply_poses`) and `Cycle` (`cycle_lerps`).
- `rsf-client` `CachedEntity` gained `time` (pose server time) and `parent_bone`.
- Not ported: the lerp convar (assumed on), admin convar values, client-simulated overrides
  (slot 805), WildlifeHazard's field, SatelliteCrash's extrapolation and the +0xB8 delay bool.
