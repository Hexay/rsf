# Vehicles: tools, vectors, repros

Index: research/vehicles-handover.md.

- World checks: `task vehicles:world`, `task horse:world`, `task mlrs:world`, `task vendor:world`, `task npc:world`.
- Vehicle regress entries: `data/regress/vehicles*.toml`, `decay-vehicles-s20.toml` (`vehicles-samdip2` 0/25). Every entry
  loads a world with cars, horses, boats, balloons and a train: ServerInit/Load paths run in all of them.
- Vectors: `data/vectors/server/{vehicles-base,-eyes,-flares,-load,-owner,-vendor,-vendor2,-vendor3,vehicle-timers,
  train-signal,sam,sam-targets,sam-heal,horse-loot,hurt}`; probes `data/vector-probes/server/`; scenarios `data/scenarios/`.
- Det A/B template: scenario `data/scenarios/vehicle-timers.txt`, vanilla `out/veh61/vvt5` (tap-bin master 48396cc2),
  ours `out/veh61/vt62f` (`+rsf.save`); compare method/sender/due/order. Same shape as npc55's removal-timers A/B.
- `replay actions` (docs/net/replay/STREAMS.md § Actions), `replay spawndiff`, `replay randdiff`; `RSF_REPLAY_UNPIN_UPDATES=1` drops
  `vehicle_tracks.updates` to test ours' own UpdateClients clock.
- Taps: `tools/tap/src/VehicleSleepTap.cs` (sleep flips + `state:"scan"` rows), `SamClockTap.cs`, `FixedGridTap.cs`.
  SAM probes: `data/probes-sam.toml`, `out/veh61/probes-rocket.toml`.
- Repros (`task repro:up|run|down`): `data/repro/{sam-dip,sam-heli,drive,car-shove-player,hab-armor,ch47-origin}.txt`.
- Probe recipe (short det capture, own clone):
  `cp -a --reflink=always /srv/agents/work/rust-builds/26139947 /srv/agents/work/rust-builds/26139947-<x>`, then from
  the worktree `OUT=out/vectors/<sys> FRAMES=720 PORT=<free> SERVER_DIR=<clone> TAP_BIN=out/tap-bin/<name>
  RSF_DET_RANDLOG=1 RSF_DET_INVOKES=0-720 RSF_SCENARIO=$PWD/data/scenarios/<sys>.txt tools/locked.sh vanilla sh
  tools/determinism-run.sh` (background, ~2–3 min); delete the clone after. Vectors: `SYSTEM=<sys> … tools/locked.sh
  vanilla sh tools/vectors-run.sh` (same scenario, writes data/vectors/).
- Which unverified ports run: a probe worktree with `rsf_vectors::cover::hit` on every unverified rsf-vehicle tag
  (research/vehicles/exact-pass.md § Wire pass), one regress run, read its coverage.json.
