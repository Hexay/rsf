# Electricity handover (fix-io3)

Branch `fix-io3` (worktree `/srv/agents/work/rf-io3`), from fix-io2, origin/master merged.
Every port carries `/// port:`; checked by `cargo test -p rsf-io --test vectors` (dirs `data/vectors`,
`io-queues`, `io-logic`, `io-devices`) and the IO world check (`task` io world, `RSF_IO_WORLD`).

## Done (fix-io3)

1. **Memory cell** (`ElectricalDFlipFlop`, `logic.rs`). Dedicated rigs in `data/scenarios/io-logic.txt`
   (m1 priority sequences, m2 unpowered set/reset, m3 outputs looped to own inputs). Confirmed:
   Set > Reset > Toggle; Toggle flips on every powered input-0 update (MarkDirty re-sends nothing);
   output 0 before output 1; short circuit sends 0. `GetDesiredState` is traced. All pass:
   GetDesiredState 27, UpdateState 39, UpdateFromInput 54, UpdateOutputs 58.
2. **HBHFSensor** (`detector.rs`): UpdatePassthroughAmount (count via `Env::count_detected_players`),
   BaseDetector OnObjects/OnEmpty invokes, SetRange clamp, passthrough, Save/Load (genericInt1).
3. **PowerCounter**: display mode (Reserved3), 999 clamp, 0 floor, reset target; every captured call
   passes (io-logic).
4. **DoorManipulator** pairing (`door_pair.rs`): FindDoor (host physics query; vectors replay its
   recorded rets), SetupInitialDoorConnection, DoActionDoorMissing, Init, SetTargetDoor; entityRef save.
   Vectors on monument manipulators #1026/#1056 (spawned unframed doors die in vanilla).
5. **ElectricWindmill** (`windmill.rs`, `perlin.rs`): `Mathf.PerlinNoise` ported from the Linux
   UnityPlayer.so (3D improved Perlin at z=0 over |x|,|y|, double-hashed corners, `(n+0.69)/1.483`, no
   clamp; 6000/6000 native points). WindUpdate, AmIVisible, GetWindSpeedScale 60/60, GetWindAimDir.
   Server: cached height from a GamePhysics trace, WindUpdate as a host invoke. The wheel's
   GetOceanNoiseSpeed uses the same Perlin (`wheel::ocean_noise_speed`).
6. **CeilingLight** (`lights.rs`): IOStateChanged, MarkRecentlyHit (on deploy, 15 s reset),
   ResetRecentlyHit, RefreshGrowables (host no-op TODO).
7. **RAND switch**: `rsf.call rnd RandomRoll` records the draw directly: RandomRoll 27 pass.

Vector totals: data/vectors 951/0, io-queues 228/3 (known gaps), io-logic 724/0, io-devices 482/0.
World check: `data/scenarios/io-world-queue.txt` (deployed button pulse, low vs high priority
queues, monument button/light/manipulator), vanilla run `out/io-world-queue`: 12/12 identical; io-world2 25/25.
Gate: `tools/fixgate.sh` green on 9c3f716c (selected all 165 regress entries: 165 pass, no accepts).

Gotchas: `queues::with_env` must flush through a non-generic fn (with_io's host invokes call
with_env; a closure there recursed instantiation). Vector door nodes get `Busy` on an Open flip
(the host's animator, `vector/mod.rs::start_door_animators`).

## Open (next)

- HBHF on the server: `ServerEnv::count_detected_players` returns 0 (TODO): needs the detector's
  trigger volume (not in truth) and player occupancy.
- Vectors: FindDoor nested inside DoAction is not recorded (probe only direct callees), so those
  DoAction/Init cases skip. Probe FindDoor as its own fn or record nested rets.
- Not started: CCTV_RC, ModularCarGarage, SpinnerWheel, SlidingProgressDoor queues.
- Catcher liquid (ADD_RESOURCE/COLLECT host invokes ignored), wheel `wwm` mountable: the io-queues
  known gaps.
- CeilingLight RefreshGrowables: farming reads artificial light live; no push.
- `queues::SAMPLER_LOCAL` is a placeholder sun-sampler transform.
- Census not regenerated: `task rsre -- census`.
- Fluid network / sprinklers (needs fix-gatherfarm).
