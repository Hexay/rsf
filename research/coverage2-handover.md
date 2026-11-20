# fix-coverage2 handover (selective gate beyond rsf-server)

Mechanism: docs/net/REPLAY.md § Selective gate. Code: tools/porttags/src/{select,graph,cover,inputs,fns,lint}.rs,
crates/rsf-cover, `#[rsf_port::track]` (crates/rsf-port).

## Design
- (c) graph over every workspace crate the replay links, per-crate name counts (rsf-server resolution
  unchanged); trait methods climb from their impl type; types climb to fields spelling them; an
  item's own line (derive/serde) changes its members; impl headers change their fns.
- (a)+(b) `#[rsf_port::track]`: one bit per fn in any crate (`rsf_cover`), tag = port tag or
  `module_path!()::fn`. coverage.json gains `tracked` (all tracked tags); an entry whose `tracked`
  lacks a changed track tag is selected ("recorded before a changed fn was tracked") until its next
  plain replay. rsf-farm port fns carry it (`lint::TRACKED`, `lint --fix`).
- data/: each closure source line naming `data/<top>` counts as a changed line (comments/notes
  skipped); Cargo.lock: ALL only if a package of the replay closure changed; any Cargo.toml → ALL.
- tools/replay: only lines in `#[track]` fns map; anything else ALL.

## Measured (60 first-parent master commits to 881f30de, `porttags select --base c~1 --head c`)
- master porttags: median 184 selected, ALL 39/60 (65%). New: median 184, ALL 38/60 (63%).
  One commit flipped (d0e58818: data/repro only → 8 entries).
- Remaining ALL blockers: tools/replay driver (sole blocker in ~15 commits: multi.rs,
  multi_pins.rs, clock_ticks.rs, statediff/, regress/), rsf-plugins hooks!/sites! macro lists (3),
  rsf-port (2), io device dispatch, probe/* infra. Merged branches touch the driver almost always.
- Soundness: strace of two dropped entries (mutate-r1, ai10-critters) under `regress run`: the
  replay processes open only data paths code spells (ai, probes.toml, replay-allow, statediff-allow,
  schema, regress); data/repro and data/vectors are read only by the outcome-cache hasher
  (regress/cache.rs). No miss found; only one history commit exercised a new drop, so the graph's
  new paths are untested against real moves.
- Overhead: clocks-s5 + mutate-r1, 2 runs each: master 24.1/19.5 s, new 20.8/18.0 s (noise);
  outcomes identical.

## Next
- Place `#[track]` on conditional fns of the driver (per-pin-record builders in multi_pins.rs,
  probe_*.rs) and of rsf-server pin appliers; a track on an always-run system selects everything.
- Extend `lint::TRACKED` crate by crate (rsf-ai, rsf-deploy, rsf-vehicle, …): needs rsf-port +
  rsf-cover deps; history gain was ~0 since lib edits already climb to rsf-server callers.
- Known gap kept from master: the climb ignores dead-end branches (a system with no instrumented
  callee) and the bare-name file restriction; merge-wave's full regress backstops both.
