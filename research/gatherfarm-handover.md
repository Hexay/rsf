# gatherfarm handover (2026-11-12, second pass)

Branch `fix-gatherfarm` (worktree /srv/agents/work/rf-gatherfarm, pushed), with
`fix-gatherfarm-tools` (e193d20c) merged in aeeac221. Docs updated: GATHER.md § Quarries,
FARMING.md, METABOLISM.md (LiquidWeapon).

## Done

| Item | Status | Evidence |
|---|---|---|
| 1 splash → planters | partly | `liquid/splash.rs`; water guns `liquid/weapon.rs`. Sprinklers need the fluid IO network. Not world-checked. |
| 2 worm/grub on pick | fixed | rsf-farm `harvest::distribute_items`; farm vectors pass. |
| 3 ceiling light | fixed | `farming/artificial.rs::light` (bounds closest point). |
| 4–6 chainsaw, weak-spot bypass, teas | merged | tools branch, see GATHER.md § Gathering. |
| BetterGenes | fixed | `farming::on_deployed_genes` (`GrowableEntity.OnDeployed`), not vector-checked. |
| 7 quarries | static ported | `deployable/quarry/` (GATHER.md § Quarries), `tests/quarry.rs`. Deployed extractors: no `ResourceDepositManager` deposit (they burn fuel, make nothing). Not world-checked. |

Regress state≠ +1/+2 in six windows (first gate, d7518384): our `LiquidWeapon.Save` overwrote a
boxed/dropped gun's saved magazine contents with 0 (vanilla kept 20 / 5). Fixed in c5d3f2f3; the six
re-ran at or below their state ceilings. Removing the stale `updatemodifiers` allow showed ours
sent `UpdateModifiers` at every window start (vanilla's live server had sent it long before):
7227abcc marks a live window's sleepers' modifiers as sent.

## Third pass (2026-11-13)

- drops-backpack-s9 42 vs 41: conn …4267 #65 DoPlace lost `spawn foundation` + `frame_place`.
  The static quarries' children (engine switch, hopper, fuel storage) now exist in vanilla's groups
  (vanilla sends them: 11 snapshots; master sent none); their members eat UpdateSubscriptions'
  entitybatchsize budget, so the post-teleport pass reaches the foundation's cell one pass late.
  Accepted (117da329, `Regress-Accept` trailer).
- `updatemodifiers` allow: kept. 7227abcc was right only for windows on a long-running vanilla; on
  a freshly booted one (s1/s2/r1 windows) every sleeper is dirty. `rsf.pins modifiers_unsent_users`
  (tools/replay `modifier_sends.rs`, 789c6457) restores the send; ours' counts equal vanilla's in
  the windows checked, but ours reaches the first player tick after EnterGame before the replayed
  client's first action (vanilla: after it), so the send lands in the unscored join (ai5-roam,
  misc15-familiarity still show `missing`). Next step for the entry: the join's EnterGame →
  first-tick phase (`update_phases_by_user`) or scoring the join's sends.
- FULL gate green: `out/gate/rf-gatherfarm-20261113-015425` (165/165).

## Not run on this box

`task capdiff:gather`, `task replay`, `task replay:new N=1|2`: no pwsh, no `out/corpus`, no
`out/tap/w5-vanilla` on the Linux devbox (Windows-era data). Run them where the corpus lives.

## Next

1. Merge (FULL gate green, see above).
2. Quarry world check: botfarm repro on bigmap (2000/2026: three static quarries, one pump jack):
   diesel in, StartEngine, hopper contents after N × 5 s vs ours.
3. Deployed quarries: `ResourceDepositManager.GetOrCreate` (20 m cells, random deposits) +
   `SurveyCharge`/`SurveyCrater`.
4. Sprinklers after the fluid IO network.
