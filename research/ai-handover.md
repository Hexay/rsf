# AI port handover (branch fix-ai2, worktree /srv/agents/work/rf-ai2)

Task: port the Gen2 animal AI decision layer exactly (research/porting-plan.md system 7).
State, oracles, boundary and next steps: docs/server/AI.md. Recon: research/ai/*.md.

## Re-run the oracles

- Capture (≈4 min, background, needs a free install clone):
  `RSF_PROBE_MAX_MB=3072 SERVER_DIR=<clone> PORT=29420 FRAMES=3200 VEC_OUT=out/vectors/ai/vec
  SYSTEM=ai TAP_BIN=out/tap-bin/ai RSF_TAP_NAV=1 KEEP_NAVMESH=1 tools/locked.sh vanilla sh
  tools/vectors-run.sh`. The det run is deterministic: same lives, same answers each time.
- Trim: `grep -v` depth-0 `SenseComponent.(CanTarget|ClearTarget)` → probe-f.jsonl →
  `ai-lives probe-f.jsonl data/ai-lives/basic.jsonl`; nav.jsonl = `"nav":"default"` RustNavmesh
  records with seq ≥ the `Save` record's; copy `start.navmesh` to
  `out/nav/ai-start-26139947.navmesh`.

## Gotchas

- Probe `state` lands in `pre.nodes[*].v` (this + args); a CanTarget record's first node is the
  SenseComponent, the target is the node with an id.
- Prefab fields not in `BasicParams` (e.g. TargetInRange `Offset`) come from the guard record.
- ai-lives writes records in completion order (children before their parent tick).
- Generic `object[] __args` finalizers lose callee out-param writes: NavTap uses typed `ref` postfixes.
