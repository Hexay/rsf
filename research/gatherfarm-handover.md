# gatherfarm handover (2026-11-12)

Branches: `fix-gatherfarm` (worktree /srv/agents/work/rf-gatherfarm, pushed) and
`fix-gatherfarm-tools` (worktree /srv/agents/work/rf-gatherfarm-tools, sub-agent, not merged).

## fix-gatherfarm (farming + water)

| Item | Status | Evidence |
|---|---|---|
| 1 splash → planters | partly | `liquid/splash.rs`: planters are splashables (`PlanterBox.WantsSplash/DoSplash` from rsf-farm; salt → saturation 0, radioactive → `KillAllPlants`), LOS from planter+up (mask 136314880) and once one passes, players count in the share but get nothing; no ownership check. Water guns: `liquid/weapon.rs` ports `LiquidWeapon` (Start/StopFiring, PumpWater, FireTick repeat, CurrentRange curve, fun-water splash, Fun_Water RadiusDamage, pressure Save/Load). Sprinklers skipped: they draw water via the fluid IO network, unported (`rsf-io` base.rs "electric only"). Not world-checked: no vanilla capture of `PlanterBox.DoSplash`. |
| 2 worm/grub on pick | fixed | `rsf-farm` `harvest::distribute_items` between GiveFruit and ResetSeason on the farm's stream; chances from truth components.json (`Plants::add_dispensers`, server fills from `Prefabs`). Vector oracle no longer jumps Random to the exit state at a drop (drops draw 0: PickFruit vectors' draw counts = coin counts), so `GrowableEntity.PickFruit` 3/3 now checks the draws. Farm vectors 392 pass / 0 fail. |
| 3 ceiling light | fixed | `farming/artificial.rs::light`: `SqrDistance` = closest point of the light's world bounds (center y −0.35, extents 0.5/0.35/0.5), managed sqrMagnitude, no LOS. Leaf is answered from the record in vectors, so not vector-checked. |

Gate at d7518384 (`out/gate/rf-gatherfarm-20261112-171651`): build/porttags/tests/clippy ok;
regress 159/165 pass, 6 FAIL all on `state≠` only by +1/+2 (combat3-groundwatch-s40 849>847,
inv5-weaponmod-s30 107>106 but differ 26<29, items2-uids-s8 147>145, mount-dpvshallow 146>144,
vehicles2-horseupdate 497>495, world-paint 1047>1046 but differ 53→51). Not investigated: first
suspects are `LiquidWeapon.Save` (water guns now carry `baseProjectile`; check the statediff field),
the worm/grub draws, planter splash saturation. Accept only if the diff shows vanilla has the same
field/value. Not run:
`task capdiff:gather`, `task replay`, `task replay:new N=1|2`, `FULL=1 tools/fixgate.sh`.
GATHER.md / FARMING.md not yet updated (FARMING.md § Ported: add DistributeItems to `harvest`,
planter splashes now reachable; § Server: artificial light origin; liquid weapon in GATHER/liquid docs).

## fix-gatherfarm-tools (sub-agent: items 4–6)

Chainsaw engine RPCs/ammo/hit flags (item 4), ResourceGatherItemConfig hotspot bypass in
`TreeEntity/OreResourceEntity.OnAttacked` (item 5, claim confirmed in the decompile), tea/yield
modifiers + `CalculateGatherBonus` (item 6). Done in one commit `e193d20c` (pushed): chainsaw
(`weapons/chainsaw*.rs`, `truth/chainsaw.rs`; player owners), bypass (`gather/bypass.rs`,
`truth/gather_items.rs`; Jackhammer `Server_SetEngineStatus`), `PlayerModifiers` (add/remove/tick/
save/load, `UpdateModifiers` RPC, consumables, `keepteaondeath`) + `gather/yield_bonus.rs`.
rsf-server tests 507 pass, clippy clean; `hurt-chainsaw-s25` state≠ 143→141 (not `--update`d).
Deferred: NPC chainsaw, CollectedForCrafting, non-yield modifier effects, softcore gather rate.
Notes: `data/replay-allow.toml` "rpc updatemodifiers(own)" entry is now stale (ours sends it);
`entity/held.rs` and `truth/fields.rs` are at 300 lines (split before adding). Expect conflicts with fix-gatherfarm in `entity/invoke.rs`,
`schedule/invokes.rs`, `persist/rehydrate.rs` (both add held-entity hooks): keep both sides.

## Next

1. Merge fix-gatherfarm-tools into fix-gatherfarm; `task capdiff:gather` (note.inv equal to
   vanilla), `task replay`, `task replay:new N=1` and `N=2`; regress: the worm/grub draws shift the
   `GrowableEntity` site in windows with picks (a move toward vanilla: Regress-Accept trailer if an
   entry moves).
2. Item 7 (not started): static monument `MiningQuarry` (miningquarry_static, pumpjack-static:
   `UpdateStaticDeposit` fixed table, child EngineSwitch/FuelStorage/Hopper, `EngineSwitch.Start/StopEngine`
   MaxDistance 3, `FuelCheck` diesel_barrel, `ProcessResources` every processRate, Save/Load
   `miningQuarry.extractor`) is bounded; deployed quarries need `ResourceDepositManager` (random
   deposits per cell) + `SurveyCharge`/`SurveyCrater` — larger.
3. Sprinklers need the fluid IO network first.
4. `FULL=1 tools/fixgate.sh`, docs once, push; delete both worktrees' scratch.
