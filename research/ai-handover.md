# AI port handover (branch fix-ai4, worktree /srv/agents/work/rf-ai4)

Task: port the Gen2 animal AI decision layer exactly (research/porting-plan.md system 7).
State, oracles, boundary, server wiring and next steps: docs/server/AI.md. Recon: research/ai/*.md.

## Re-run the oracles

- Capture (≈4 min, background, needs a free install clone; ports 29440/29442 are taken, use 29460):
  `RSF_PROBE_MAX_MB=3072 SERVER_DIR=<clone> PORT=29460 FRAMES=3200 VEC_OUT=out/vectors/ai/vec
  SYSTEM=ai TAP_BIN=out/tap-bin/ai RSF_TAP_NAV=1 KEEP_NAVMESH=1 tools/locked.sh vanilla sh
  tools/vectors-run.sh`. Lives are deterministic; the start navmesh is not (differs per run), so
  replace lives data and navmesh together. The sight data (vision.jsonl) stands alone.
- Lives trim: `grep -v` depth-0 `SenseComponent.(CanTarget|ClearTarget)` → probe-f.jsonl →
  `ai-lives probe-f.jsonl data/ai-lives/basic.jsonl` (also writes nav.jsonl, clock.jsonl and
  `data/ai/prefabs-26139947.jsonl`); copy `start.navmesh` to `out/nav/ai3c-start-26139947.navmesh`
  (rename the tests' default with it).
- Sight trim: `ai-vision <probe.jsonl> <dir> 10` (streams; ~140 MB peak, 16 s on 3 GB) →
  `vision.jsonl` (10 sense ticks per owner, ~11 MB) to data/ai-lives/; `senses.jsonl` lines of
  classes already in the prefab file are appended to `data/ai/prefabs-26139947.jsonl` (other
  classes, e.g. ScientistNPC2, would get an animal brain).
- ticks.jsonl: the capture's `RustNavMeshAgent.Tick` lines of the lives' entities, `pre` cut to
  `clk` + `_nextPositionNS.Value`, `baseEntity.transform.{position,rotation}`, `followingPath`,
  `currentSpeed` (a 30-line Python filter; ~10 MB for 14 lives).
- Bigmap navmesh: `tools/map-sav.sh` on 2000/2026 copies vanilla's boot navmesh next to the .sav;
  staged as `out/nav/proceduralmap.2000.2026.289.navmesh` (regress `live_animals` reads
  `out/nav/<map>.navmesh`).

## Live animals in replays

`live_animals = true` under an entry's `[replay]` (or `RSF_REGRESS_LIVE_ANIMALS=1` for a trial of
all) passes `+rsf.ai … +rsf.ai.live 1`: pins and bites of covered classes are dropped, the rest stay
puppets; server.log says how many (`rsf.ai.live: X of N animal pins …`). An entry counts only if
it drops some.

## Gotchas

- Never hold a whole capture in memory (3 GB probe → 23 GB RSS stalled every agent's scope):
  stream it, keep heads/offsets, re-read chosen lines.
- Probe `state` lands in `pre.nodes[*].v` (this + args); a CanTarget record's first node is the
  SenseComponent, the target is the node with an id.
- Prefab fields not in `BasicParams` (e.g. TargetInRange `Offset`) come from the guard record.
- ai-lives writes records in completion order (children before their parent tick).
- Generic `object[] __args` finalizers lose callee out-param writes: NavTap uses typed `ref` postfixes.
- `OnDied` drops the agent (death root motion is not ported); the dying state's exit still
  zeroes `_desiredSpeed` (`ResetPath`), which `State_Dead` reads (server: `Parts::corpse`).
- A `StartRagdoll` with no clip runs inside `State_Dead.OnStateEnter`: its loot draws move Random.
- Only Chicken's prefab data has a `State_Dead` record: other classes drop the corpse on the FSM
  tick that enters Dead (no clip delay) until their death clips are captured.
- `brain::init` runs before `puppet::init` (live AI decides which pins to drop).
