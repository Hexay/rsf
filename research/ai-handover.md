# AI port handover (branch fix-ai3, worktree /srv/agents/work/rf-ai3)

Task: port the Gen2 animal AI decision layer exactly (research/porting-plan.md system 7).
State, oracles, boundary, server wiring and next steps: docs/server/AI.md. Recon: research/ai/*.md.

## Re-run the oracles

- Capture (≈4 min, background, needs a free install clone; ports 29440/29442 are taken, use 29460):
  `RSF_PROBE_MAX_MB=3072 SERVER_DIR=<clone> PORT=29460 FRAMES=3200 VEC_OUT=out/vectors/ai/vec
  SYSTEM=ai TAP_BIN=out/tap-bin/ai RSF_TAP_NAV=1 KEEP_NAVMESH=1 tools/locked.sh vanilla sh
  tools/vectors-run.sh`. Lives are deterministic; the start navmesh is not (differs per run), so
  replace data and navmesh together.
- Trim: `grep -v` depth-0 `SenseComponent.(CanTarget|ClearTarget)` → probe-f.jsonl →
  `ai-lives probe-f.jsonl data/ai-lives/basic.jsonl` (also writes nav.jsonl, clock.jsonl and
  `data/ai/prefabs-26139947.jsonl`); copy `start.navmesh` to `out/nav/ai3c-start-26139947.navmesh`
  (rename the tests' default with it).
- ticks.jsonl: the capture's `RustNavMeshAgent.Tick` lines of the lives' entities, `pre` cut to
  `clk` + `_nextPositionNS.Value`, `baseEntity.transform.{position,rotation}`, `followingPath`,
  `currentSpeed` (a 30-line Python filter; ~10 MB for 14 lives).

## Gotchas

- Probe `state` lands in `pre.nodes[*].v` (this + args); a CanTarget record's first node is the
  SenseComponent, the target is the node with an id.
- Prefab fields not in `BasicParams` (e.g. TargetInRange `Offset`) come from the guard record.
- ai-lives writes records in completion order (children before their parent tick).
- Generic `object[] __args` finalizers lose callee out-param writes: NavTap uses typed `ref` postfixes.
- `OnDied` drops the oracle's agent (death root motion is not ported); the dying state's exit still
  zeroes `_desiredSpeed` (`ResetPath`), which `State_Dead` reads.
- A `StartRagdoll` with no clip runs inside `State_Dead.OnStateEnter`: its loot draws move Random.
