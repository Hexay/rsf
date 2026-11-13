# gatherfarm handover (2026-11-13, fourth pass: fix-gatherfarm2)

Branch `fix-gatherfarm2` (worktree /srv/agents/work/rf-gatherfarm2, off origin/master 84f03f58).
Earlier passes (fix-gatherfarm, merged): splash, worm/grub, ceiling light, chainsaw/teas,
BetterGenes, static quarries, the `modifiers_unsent_users` pin — see git log and GATHER.md /
FARMING.md.

## Done

| Item | Status | Evidence |
|---|---|---|
| Deployed quarries and pump jacks: `ResourceDepositManager` | ported | rsf-deploy `quarry/deposit.rs` (`CreateFromPosition`, 20 m cells, seed `World.Seed + World.Salt`); server `deployable/quarry/deposit.rs` (`ResourceDeposits`, shared per cell, never saved). `server.salt` convar, default 1 (vanilla's default). Vanilla never depletes `amount`: nothing to port. |
| `MiningQuarry` FuelCheck / ProcessResources | moved to rsf-deploy `quarry/process.rs` | server drives it through `tick.rs` (`QuarryEnv`). |
| `BaseResourceExtractor.ServerInit` crater kill (3 m) | ported | `quarry::clear_craters`; craters only come from saves (SurveyCharge not ported). |
| Vector probes | 30/30 FuelCheck, 65/65 ProcessResources pass | `data/vector-probes/quarry.toml`, `data/scenarios/quarry.txt`, `SYSTEM=quarry FRAMES=2400 tools/vectors-run.sh` (own install `SERVER_DIR=…/26139947-gf2 PORT=29460 TAP_BIN=out/tap-bin/determinism-gf2`); re-extracted with `--cap 200 --per-shape 16`. Includes the run-out (SetOn false + invoke cancel) and a second barrel. |
| Deposit generation | 10/10 deployed deposits bit-exact | `tests::quarry_vanilla::deployed_deposits_match_vanilla` (ignored; needs out/m2-26139947 + out/truth/26139947). `scan` there lists spots. |
| Goal 2: static quarries vs vanilla | checked | Same scenario: s0 None, s1 Basic, s2 Sulfur, s3 HQM, static pump jack. Per 5 s cycle (workToAdd 40): Basic 40 metal + 200 stones, Sulfur 40, HQM 2, None 133 stones/8 metal/5 sulfur (+hqm every ~2 cycles); one diesel barrel = 1000 work = 25 cycles. All pass as vectors. |
| World check (ours `+rsf.scenario` vs vanilla det-end.sav, `replay statediff`) | 13/14 extractors equal | Hopper/fuel contents equal except dq1: ours 122/11 vs vanilla 102/9: one extra tick. dq1's 10 s ProcessResources was due on frame 2000, the same frame as the scenario's `EngineSwitch false`. Vanilla ran the step first, ours ran the invoke first. This is a general same-frame invoke-vs-scenario order question, not quarry logic. Next run: move that step off the tie, or look at it under RSF_DET_INVOKES. |

Commit b8e353d9. Gate: see the push commit (plain `tools/fixgate.sh`, ALL 165 entries since
rsf-deploy changed).

## Open

1. **Goal 3, the `rpc updatemodifiers(own)` allow (not done; entry kept).** Diagnosis, from ai5-roam
   replayed with this branch (`modifiers_unsent_users` = [the bot]):
   - ours' EnterGame runs on the Ready frame. FinishLoading = 0, and the pins' clock starts there.
   - On the next frame `admission::gather_players_to_update` snaps the unpinned player onto the
     grid with `grid_after(now - i/2)`. The grid point it finds is the EnterGame tick itself (≤
     now), so ours admits the player at once and sends `UpdateModifiers` before the client's first
     action (vanilla 0.032 s). Vanilla's next tick is one period (0.125 s) after FinishLoading.
   - Candidate fix, ungated, saved at
     /tmp/claude-1001/-srv-agents-work-rustframework/6c225397-120f-4980-bd14-0b60e315c225/scratchpad/admission-join.patch
     (tmpfs; it is one line): call `grid_after(world, s, (now - i / 2.0).max(last + i / 2.0))`,
     which never picks a grid point at or within half an interval of the last update.
   - Next step: apply it, `regress run` the 17 entries the allow covers plus a quick tier, remove the
     allow only if every entry stays within its ceilings. Window rejoins (preconnected, `last` long
     before) are unchanged by it.
2. **Botfarm repro of a placed quarry (bigmap): not run.** The bot script has no deploy-an-item step
   (`box` only) and no RPC to the EngineSwitch. It needs a `deploy <item>` step plus an
   `rpc <target> StartEngine` step in `crates/rsf-client/src/bot/script.rs` first.
3. `SurveyCharge.Explode` (crater, ore drops with aim-cone draws, the 10 s `lastSurveyTime`) is not
   ported. Softcore `gather_rate` is in the tick but untested.
4. Sprinklers still wait on the fluid IO network.

## Merge notes

- Truth: none to install. Nothing reads a new truth file. The tests read out/truth/26139947
  items.json (already there).
- New checked-in data: `data/vectors/MiningQuarry.*.jsonl` (5 files, ~650 KB),
  `data/vector-probes/quarry.toml`, `data/scenarios/quarry.txt`.
- `task vectors` (rsf-deploy) covers the quarry vectors. fixgate's PKGS does not test rsf-deploy;
  run `cargo test -p rsf-deploy` too.
