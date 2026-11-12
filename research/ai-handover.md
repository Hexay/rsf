# AI port handover (branch fix-ai5, worktree /srv/agents/work/rf-ai5)

Task: port the Gen2 animal AI decision layer exactly (research/porting-plan.md system 7).
State, oracles, boundary, server wiring: docs/server/AI.md. Recon: research/ai/*.md.

## Why live animals wander differently (fix-ai5)

Tool: live regress runs write `aitrace.jsonl`; `replay aicmp <last-dir>` compares it with the
window's vanilla (AI.md § Trace and mid-life restore). Findings, in order of weight:

1. **Mid-life state.** Vanilla saves no FSM state and a window opens on a running server; ours
   started every animal fresh (`WaitForNavmesh` → `Roam` on the first tick, before the window's
   clock). Old windows hold nothing to restore from. Fixed for new captures: HerdTap
   `gen2_state` (+ snapshot at each `rsf.mark`) → `brain/restore.rs`. On ai5-roam-warm the
   restored animals' Idle/Roam phases now match vanilla to ≤ 0.2 s until they diverge.
2. **Draws.** Old windows' rand.jsonl has no Gen2 sites (RandTap lacked them), so ours drew from
   per-site streams. Fixed for new captures: 7 Gen2 sites, tagged per animal (`ent`), replayed per
   brain scope. Idle/Sleep lengths now equal vanilla's exactly.
3. **Roam destinations still differ** (0/16 matched roams < 1 cm, typically 30–115 m apart) while
   entry times match: the pinned `TrySetRoamDestination` / `SampleConnectedPositions` calls are
   consumed differently (nesting? `outermost` keeps only outer calls of the same site; check
   `SampleConnectedPositions` nested in `TrySetRoamDestination`), or the navmesh differs. Next
   lead: compare ours' randlog per animal with the window's tagged calls for one roam.
4. **Flee from the bot**: vanilla animals flee the player (Flee entries ours lacks) → the sight
   capture with players (goal 2) is the next port check.
5. Roam walks take ±0.5 s longer/shorter than vanilla's (locomotion inputs: frame dts, runtime
   navmesh); minor next to 3.
6. Spawned-in-window animals kept their pins under `rsf.ai.live` (init could not see them):
   fixed (`puppet::release`).

Old entries: the 120 failing live entries cannot improve from 1–2 (their captures lack the
records); a re-trial after this branch is still worth running once (5 and 6 apply).

## Captures

- Own vanilla: clone `/srv/agents/work/rust-builds/26139947-ai5` (delete when done), port 29540,
  `TAP_BIN=out/tap-bin/ai5 BOTFARM_REPRO_RUN=ai5 tools/locked.sh vanilla target/sim/botfarm repro
  up --server-dir <clone> --port 29540`, then `repro run data/repro/animals.txt --reset` twice
  (the first warms the population; a fresh boot has no animals at the save).
- Gotcha: tools/tap-run.sh deploys the previous DLL when `dotnet build` fails (the grep hides the
  error): compile the tap by hand first. Always pass `TAP_BIN` (the default bin is shared).
- Gotcha: patching `BaseEntity.Save` from the tap runs FileStorage's initializer before the
  identity exists (vanilla fails to load its save).
- `ai5-roam` / `ai5-roam-warm` sources (`out/botfarm/ai5/r*`) were overwritten by later runs;
  the regress copies in `out/regress/` are the reference.

## Re-run the life/sight oracles

- Capture (≈4 min, background, needs a free install clone):
  `RSF_PROBE_MAX_MB=3072 SERVER_DIR=<clone> PORT=29460 FRAMES=3200 VEC_OUT=out/vectors/ai/vec
  SYSTEM=ai TAP_BIN=out/tap-bin/ai RSF_TAP_NAV=1 KEEP_NAVMESH=1 tools/locked.sh vanilla sh
  tools/vectors-run.sh`. Lives are deterministic; the start navmesh is not, so replace lives data
  and navmesh together. The sight data (vision.jsonl) stands alone.
- Lives trim: `grep -v` depth-0 `SenseComponent.(CanTarget|ClearTarget)` → probe-f.jsonl →
  `ai-lives probe-f.jsonl data/ai-lives/basic.jsonl`; copy `start.navmesh` to
  `out/nav/ai3c-start-26139947.navmesh`. Sight trim: `ai-vision <probe.jsonl> <dir> 10`.
- Bigmap navmesh: `tools/map-sav.sh` on 2000/2026 → `out/nav/proceduralmap.2000.2026.289.navmesh`.

## Gotchas

- Never hold a whole capture in memory: stream it.
- Probe `state` lands in `pre.nodes[*].v`; prefab fields not in `BasicParams` come from the guard
  record; ai-lives writes records in completion order.
- `OnDied` drops the agent; only Chicken has a captured `State_Dead` (others drop the corpse on
  the tick entering Dead).
- `brain::init` runs before `puppet::init`.
