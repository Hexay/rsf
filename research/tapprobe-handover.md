# fix-tapprobe handover (round 8, capture tooling)

Worktree rf-tapprobe (branch fix-tapprobe), clone rust-builds/26139947-tapprobe (k=27, port 29640),
own tap build `TAP_BIN=out/tapprobe/tap-bin`, repro state `BOTFARM_REPRO_RUN=repro-tapprobe`. All
removed at the end of the round. A worktree's target/sim needs libsteam_api.so copied from the main
checkout's target/sim (botfarm's stage_steam_lib looks in target/sim/build).

## Pushed

1. 443b8c1aa SaveInfo + msg probes. Tap `ProbeSave.cs`; rsf-vectors `Vector::msg`, `check::compare_msg`;
   bench `vector/save_arg.rs`; vectors data/vectors/server/npc-networking-net (12).
2. 85e916f58 `ProbeTargets.OwnerOf` for any EntityComponent<T> (`BaseEntityOf`): a filtered
   NPCNetworking.Tick went 0 → 2640 records.
3. 009a1b58e the replay drops vector `skip` records (`probes::load`).
4. 7e07fc972 RSF_PROBE_MAX_MB per window (reset on re-arm), RSF_PROBE_HARD_MB per process
   (PROBES.md § Size limits).
5. 691a4819f..677160a7f `livestock_cond` at every mark (LivestockTap.cs) → `ClockPins.livestock_cond`;
   entries livestock-herd-cond-r11, combat4-hurtparent-cond-r12 (nonzero unsent on 12639/12685).
6. 6114984a4..079729bbe sense memory: entity-keyed Dictionaries and VisibilityStatus (ProbeSense.cs),
   include.txt keys, bench `animal/brain/vector_sense.rs`; vectors npc-networking-sense (bears).
   Its 3 Target vectors fail on ours' livestock team gap (known.txt; fix-gen2fsm 3810e8dfd).
7. 9aa62498c..ec18b3dd9 `overgraze_cell` at every mark (GrazeTap.cs) → `ClockPins.overgraze_cell`;
   entry livestock-herd-graze-r15 (13 cells at start-2).

## Open

- The old Target vectors (GetEyeTransform ×3 incl. Wolf2, NPCNetworking.Tick #4784) predate the
  sense keys: recapture with npc-networking.toml (has them) beside wolves/bears.
- `replay probes-gen --vectors npc-networking` from today's packets drops observer/observerResolved
  and resets cap: the toml was hand-edited with only the include.txt keys.

## Findings

- A fresh boot's livestock start at conditionUnsentHealth 0 and with no GrazedCells: a window needs a
  warm daytime window before it (out/tapprobe-style `console env.time 10`, `box`, `wait 240000`).
- `when = { frames = "a-b" }` without det mode counts raw frames from boot: on a warm repro it turns
  everything down after the boot window; use `prefab`/`ent`. Caps don't reset on re-arm.
- A killed rustc can leave a librsf_server rlib with undefined `anon.*.llvm` symbols:
  `cargo clean -q -p rsf-server --profile sim`.
- porttags lint refuses `#[cfg(test)]` in rsf-server's lib (tests go in crates/rsf-server/tests/server/);
  porttags pins needs every new ClockPins section in data/pins.toml.
- The viewer's (forConnection player's) save moves between pre/post snapshots: never compared.

## Files read

- out/decomp/26139947/src/Assembly-CSharp: NPCNetworking.cs:56-64 (SaveComponent), BaseNetworkable.cs
  :26-74 (SaveInfo), EntityComponent.cs (baseEntity), Rust.Ai.Gen2/LivestockAnimal.cs:1519-1561
  (TickCondition), Rust.Ai.Gen2/SenseComponent.cs:27-110 (VisibilityStatus), :337-341 (memory), :586
  (FindLKP), :704 (GetEyeTransform), :1043-1081 (StanceToward, HurtUsRecently), OvergrazedArea.cs:1-112.
