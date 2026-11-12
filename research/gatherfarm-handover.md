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

## Not run on this box

`task capdiff:gather`, `task replay`, `task replay:new N=1|2`: no pwsh, no `out/corpus`, no
`out/tap/w5-vanilla` on the Linux devbox (Windows-era data). Run them where the corpus lives.

## Next

1. Read the FULL gate at `out/gate/rf-gatherfarm-20261112-185825` (see the final report); a
   `differ` move is to be read per entry's FIRST DIVERGENCE before any accept.
2. Quarry world check: botfarm repro on bigmap (2000/2026: three static quarries, one pump jack):
   diesel in, StartEngine, hopper contents after N × 5 s vs ours.
3. Deployed quarries: `ResourceDepositManager.GetOrCreate` (20 m cells, random deposits) +
   `SurveyCharge`/`SurveyCrater`.
4. Sprinklers after the fluid IO network.
