# gatherfarm handover (2026-11-13, fifth pass: fix-gatherfarm3)

Branch `fix-gatherfarm3` (worktree /srv/agents/work/rf-gatherfarm2, off origin/fix-gatherfarm2
88604bd8 + origin/master). Earlier passes: deployed quarries + ResourceDepositManager
(fix-gatherfarm2), splash/worm/grub/teas/BetterGenes/static quarries (fix-gatherfarm) — git log,
GATHER.md, FARMING.md.

## Done

| Item | Status | Evidence |
|---|---|---|
| `SurveyCharge.Explode` + `SurveyCrater.ServerInit` | ported | server `deployable/quarry/survey.rs` (hooked in `explosive::explode_virtual`, crater init in `deployable::server_init`), rsf-deploy `quarry/survey.rs` (resurvey gate, drop counts), `rand::rotation` (4 draws). GATHER.md § Quarries. |
| Survey vectors | 8/8 blasts draw as vanilla | `data/scenarios/survey.txt`, `data/vector-probes/survey.toml`, `data/vectors/SurveyCharge.Explode.jsonl`; `SYSTEM=survey FRAMES=1400 tools/vectors-run.sh` (own install as before: `SERVER_DIR=…/26139947-gf2 PORT=29460 TAP_BIN=out/tap-bin/determinism-gf2`); `cargo test -p rsf-server --lib survey -- --ignored`. Covers 10 and 6 pieces, oil cell, 100-stone cell, the 10 s gate. Vector post rng is a diff: absent = no draws; `rrt` = realtimeSinceStartup. |
| Bot script steps | added | `crates/rsf-client/src/bot/script_ent.rs`: `place`, `socket`, `spawn`, `flat`, `fill`, `rpc` (REPRO.md § Scripts). `Bot::place_on` takes `(target, socket)`. |

## Open

1. **Join-tick fix (`admission.rs` grid_after): tried, reverted; allow kept.** With the patch and
   the `rpc updatemodifiers(own)` allow removed, the full set ran 147 pass / 18 fail, every fail
   `differ +1..2` from that key (ai5-roam: `#1 rpc server_requesttrees` still missing
   `updatemodifiers`, no extra anywhere). The patch moves ours' first tick one period on, but ours'
   action clock already trails vanilla's by ~0.09 s in these windows (ai5-roam #1: vanilla 0.032 s,
   ours 0.124 s), and the grid point minus `SEND_LAG` lands ~1 ms before ours' first action.
   Next: look at why ours' window clock is offset at the join (the pins' clock vs the first
   action's stamp), not at the grid.
2. **Quarry botfarm repro: not placing yet.** A deployed quarry only goes on a survey crater
   (Socket_Specific `survey_crater`), so `data/repro/quarry.txt` = `flat` → `spawn survey_crater`
   → `socket … survey_crater/sockets/snapto` → `fill FuelStorage` → `rpc EngineSwitch …`. Vanilla
   refused every try, ours the same (0 differ): shore by Harbor (silent), "Cannot build this close
   to" Water Treatment / Substation / Harbor, "Blocked by Horse/Ore", `error_notstableenough`
   (slopes), `error_antihack_reason` (go_to into something after the teleport; at 300,410 the bot
   then found a monument quarry's FuelStorage). Next: pick the spot from the map offline (flat,
   ≥ 150 m from monuments: `flat` takes the flattest square, which is often a monument pad), or
   `entity.spawn` the crater where a box places fine; approach the crater without walking into it.
   Then `regress pin` the window.
3. Softcore `gather_rate` untested; sprinklers wait on the fluid IO network; dq1's same-frame
   invoke-vs-scenario tick (fourth pass) unresolved.

## Merge notes

- Truth: none. New checked-in data: the survey vectors/scenario/probes, `data/repro/quarry.txt`.
- fixgate's PKGS does not test rsf-deploy; run `cargo test -p rsf-deploy` too.
