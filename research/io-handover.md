# Electricity handover (fix-io2)

Branch `fix-io2` (worktree `/srv/agents/work/rf-io2`).

## Next agent: priority order (rustcircuits research)

The user's requirement for every item: port it and check it against vector probes (add probes
under `data/vector-probes/` if missing, capture, `task vectors`). RAND draws stay on the shared
random stream in vanilla's order.

1. **Memory cell**. In 26139947 this is `ElectricalDFlipFlop` (`electrical.memorycell.deployed`);
   neither the decompile nor truth has an `ElectricalMemoryCell` class. It is ported in `logic.rs`
   and its io-queues vectors pass. Still to confirm with dedicated probe cases: exact Set > Reset > Toggle
   priority, the normal output updated before the inverted one, and constant Toggle power
   flipping it on every update.
2. HBHFSensor.
3. PowerCounter. Ported; vectors pass. Add cases for the display mode and the target wraparound.
4. DoorManipulator.
5. SolarPanel / ElectricWindmill. Solar is ported and its vectors pass; Windmill is not started.
6. CeilingLight.
7. RAND switch. Ported on the lent shared stream; vectors pass. `RandomRoll` was inlined, so
   the draw is checked only through `UpdateBlocked`'s rng state.

Done before hand-back: prefab nodes now take `sourceItem` (`prefab::node_of_prefab`). Deployed
electrics queue `ElectricLowPriority`, and a deployed or smallBurst PressButton pulses max(2, input)
for pressPowerTime. Test: `crates/rsf-io/tests/prefab.rs::deployed_press_button_pulses`. No world
check for queue order yet.

## Done

- **Work queues** (`crates/rsf-io/src/workq.rs`, `tick.rs`): PersistentObjectWorkQueue.RunList
  semantics (run from `currentIndex` over the count fixed at start, swap-remove Remove), in
  ServerMgr.Update order: battery discharge → solar → water catcher → `ProcessQueue` → water wheel.
  Battery discharge moved from its own list into `io.work`; `ElectricBattery.SetDischarging` tagged.
- **SolarPanel** (`solar.rs`): ServerInit (t+4, queued), `SunUpdateWorkQueue.RunJob` draw
  Range(-2,0), SunUpdate, GetPassthroughAmount. Server env: sun from `metabolism::sun`,
  IsVisible via `entity::guards::is_visible_from`.
- **ElectricWaterWheel** (`wheel.rs`): ServerInit, RunJob, PowerUpdate, WaterUpdate, flow
  alignment, passthrough, Save (genericFloat1).
- **WaterCatcher clock** (`catcher.rs`, kept outside the power graph in `io.catchers`):
  ServerInit draw, queue, Reserved4, CollectWater (dripping flag, conditional-spawn gate, draw).
- **Memory Cell** (ElectricalDFlipFlop), **Counter** (PowerCounter incl. Save/Load, SetTarget,
  display-mode network update), **RAND switch** (RANDSwitch.RandomRoll/UpdateBlocked/UpdateFromInput)
  in `logic.rs`. RAND draws go through `io.draws` = the world's shared random stream lent to the IO
  World (`rsf-server/src/io/queues.rs` `lend_draws`/`return_draws`), at site
  `RANDSwitch.RandomRoll`, in vanilla's call order.
- `SearchLight.Update` / `SearchLight.IsMounted` port tags.

## Verification

- `cargo test -p rsf-io`: the existing electricity vectors still pass (0 fails).
- New probes `data/vector-probes/io-queues.toml` + scenario `data/scenarios/io-queues.txt`
  (solar, dry wheel, two catchers, memory cell / counter / RAND rigs, night switch at frame 3200).
  The io-queues vectors go in `data/vectors/io-queues/` and `tests/vectors.rs` checks them separately.
  Captured 2026-11-12 (298 vectors, 47 files). `task vectors` on io-queues: pass 228, fail 3, skip 67.
  Memory Cell (ElectricalDFlipFlop.* 39/39), Counter (PowerCounter.* 19/19), RAND switch
  (RANDSwitch.UpdateBlocked/UpdateFromInput/GetPassthroughAmount 11/11 + ElectricalBlocker.* 9/9),
  SolarPanel.SunUpdate 6 (2 skips: IsVisible not recorded) all pass. RandomRoll was not recorded
  on its own (inlined in UpdateBlocked, which passes along with the rng state).
  The 3 fails are known gaps, allowed by `known_gap` in `crates/rsf-io/tests/vectors.rs`:
  ElectricWaterWheel.PowerUpdate ×1 (`wwm` mountable) and WaterCatcher.CollectWater ×2 (liquid amount).
- Census: electricity "called unported" was 399 before this work. It was not regenerated after:
  run `task rsre -- census`.
- Gate: `tools/fixgate.sh` was green on 5738a6e0. The diff touches `rsf-io/src/base.rs`, so it
  selected all regress entries: 165 pass, 0 fail, no Regress-Accept needed.

## Open

- io-queues vectors: fix whatever diffs `task vectors` reports, if any (Memory Cell / Counter /
  RAND were written from decompile, so these vectors are their only check).
- Catcher liquid: ADD_RESOURCE/COLLECT host invokes are ignored (TODO in `io/mod.rs`). Collection
  rates are not in truth; climate fog factor is missing.
- Wheel: water info/flow is stubbed dry (`queues::host_init`); ocean Perlin noise is not ported
  (vector env panics on it); mountable not wired.
- `queues::SAMPLER_LOCAL` is a placeholder sun-sampler transform. Fill it per prefab from truth/vectors.
- Not started: CCTV_RC, ModularCarGarage, SpinnerWheel, SlidingProgressDoor queues; world check for the
  queues; goal 2 (fluid network, sprinklers on the gatherfarm splash path, which needs fix-gatherfarm merged);
  DEPLOYABLES.md update (do it once, from the final state).
