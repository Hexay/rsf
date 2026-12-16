# Session corpus

Manual sessions with a real `RustClient.exe`, recorded both directions. Captures live in
`out/corpus/<date>-<server>-<what>/` (gitignored: real traffic) — `tap.jsonl` (+ `server.log`); this
index is the tracked record of what each one contains. Never overwrite a session folder; add a row.

Record a vanilla session: `SEED=12345 SIZE=1000 SAVE=out/m2/proceduralmap.1000.12345.289.sav
OUT=out/corpus/<name> CAPTURE_SECONDS=3000 TIMEOUT=3600 STOP_FILE=out/corpus/stop.flag tools/tap-run.sh`, join
`127.0.0.1:28945`, then create the stop file. Ours: `rsf-server +rsf.map out/m2/…map +rsf.save out/m2/…sav
+server.ip 127.0.0.1 +server.port 28015 +rsf.capture out/corpus/<name>/tap.jsonl`, join `127.0.0.1:28015`.

| Session | Server / build | Map / save | Player did | Notes |
|---|---|---|---|---|
| `2026-10-19-vanilla-gather-realclient` | vanilla staging 25675327 | 1000/12345, M2 save | farmed, built, hit trees and an ore node, picked up hemp, planted seeds; died once (bear) and respawned | capcheck 163,255/163,255 exact (6,363 Ticks, 197 client RPCs). `task replay`: ore 23/23 and wood toasts equal vanilla's (felling bonus included; vanilla's extra −50/−200 are craft/upgrade), 0 corrections; rest is crafting/building (M3), bear, NPC |
| `2026-10-19-ours-gather-realclient` | rsf-server (M2) | 1000/12345, M2 save | same intent | user saw: no tree X markers, no wood from hits, thrown rock despawns, can't plant, odd physics standing on an ore node. Unhandled: `BaseMelee.CLProject`, `BasePlayer.OnProjectileAttack`/`OnProjectileUpdate` (rock throw) |
| `2026-10-19-ours-gather-realclient-2` | rsf-server (replay fixes) | 1000/12345, M2 save | woke, opened the inventory, ate a mushroom (from the saved player) | client NRE in `ItemModFoodSpoiling` → disconnect at ~2.5 min: restored items lost `instanceData` (fixed: `item::save::load_item`, food `OnItemCreated`) |
| `2026-10-24-vanilla-build-realclient-1` | vanilla staging **26139947** (Unity 6000.3) | 1000/12345, `out/m2-26139947` save | ~3 min: gathered, crafted 6 (2 tasks cancelled), 3 DoPlace, 1 DoUpgradeToGrade, torch, ate 4 times (mushrooms, a green berry), broke a barrel, hit one with the hammer | capcheck (26139947 codecs): 847,461 packets, 847,460 exact + 1 Tick drift (same decoded tick; docs/net/TAP.md). `task replay:new N=1`: see docs/net/REPLAY.md |
| `2026-10-24-vanilla-build-realclient-2` | vanilla staging 26139947, user as moderator | same | ~2 min: admin gives (workbench, TC, wood, stone), 12 DoPlace, 8 DoUpgradeToGrade, 3 DoDemolish, 7 crafts, an admin-given AK (4 CLProject/OnProjectileUpdate on `ak47u.entity`), TC loot; flew from ~30 s [noclip: `modelState.flying`; vanilla sent no ForcePosition]. No rotate | capcheck (26139947 codecs, same with 25675327's): 306,009 exact + 2 Tick drift of 306,011 — client-side baseline drift, not a schema change (docs/net/TAP.md). `task replay:new N=2 -- --server "+moderatorid 76561199362959075"`: 0/116 differ (docs/net/REPLAY.md), the 4 AK shots without allow-list entries since M4 W2 (docs/server/COMBAT-GUNS.md) |
| `2026-10-27-vanilla-m5-realclient-1` | vanilla staging 26139947, user as moderator; one account | same | ~12 min: gives typed at vanilla's console (`tools/vanilla-console.ps1`; in `server.log`), `decay.tick 5`/`decay.scale 100` for ~6 min; 29 DoPlace, 15 upgrades, rotate, demolish; door/code lock/key lock (codes, key, take lock, knock); boxes; bags + bed (rename, assign, compass); furnace + campfire; AK (HV/explosive ammo), rocket launcher, C4 thrown; `kill` ×3; disconnect (sleeper). `save/`: vanilla's .sav after the disconnect (+ .sav.1/.2) | replay needs `--server-log <this>/server.log` (re-sends the console gives) and `+moderatorid 76561199362959075`. No second player: B-side lock/box/revive/combat not covered |
| `2026-10-27-vanilla-m5-realclient-2` | vanilla staging 26139947, restarted on `…-1/save/` | `…-1/save/` | rejoin into the sleeper after the restart, looked around, disconnect. `save/`: vanilla's .sav after it (+ .sav.1 = `…-1`'s) | replay with `--save out/corpus/2026-10-27-vanilla-m5-realclient-1/save/proceduralmap.1000.12345.289.sav` |

Botfarm regress entries from round 7 (`data/regress/`; the run dirs are the `source` in each toml; details are in research/capture-handover.md):
- `frames-{herd-r9,animals-r10,hunt-r11,familiar-r12}`: taps with server-send frames (`sf`/`stt`, docs/net/TAP.md), and puppet snapshot deliveries pinned to them.
- `clocks3-loot-w7`, `-w8`: recaptures of clocks3-loot-s30 with data/probes-windows.toml, where the window closes come from vanilla's own invokes.
- `livestock-hurtdraw-r14`: a predator's first bite on a livestock animal with no `SenseComponent.Hurt` draw (data/probes-hurt.toml).

Animal recapture (`out/botfarm/livestock/r<n>`; `botfarm repro` with fix-wolfacq's tap, data/probes-animals.toml,
script out/livestock/recap.sh; all `--live`, `frame_grid = true`):
- `ai15-wolfpack` (r18, hunt.txt seed 3): wolves Charge/Attack/Leap away on the bot, bears biting sheep and cows.
- `ai15-hunt` (r16, hunt.txt seed 1): 24 bear bites on livestock, 16 tracking kicks, 4 deaths.
- `ai15-roam-mt` (r14, animals.txt seed 4) and `ai15-hunt-mt` (r17, hunt.txt seed 2): wolves with `mark_target`
  and agent `speed`/`damp` at the mark, live (no `+rsf.wolf.live 0`).
- `ai15-herdkick` (r13, animals.txt seed 3): bull kicks on a bear, bear bites on the bull.
Every bite's clip is timed (`RootMotionPlayer` Play/Stop; per-frame ticks on bears only). No bear-vs-wolf
fight in 13 windows (zz-ws-r27 keeps that case).

`grouporder-boxes-r1` (`out/botfarm/capture-grp/r1`; repro, 3 loopback bots, box-open): the first entry whose
rand.jsonl holds `group_order` records (docs/net/TAP.md), so ours seeds snapshot group order from vanilla's.

No spoil records (hunt-2/hunt-3 taps, before ClockTap's `spoil`); recapture with ClockTap if one matters:
`clocks-s5`, `netvis-dismountkill`, `combat2-deathmarker-s3`, `combat2-eats-s18`, `combat3-groundwatch-s40`,
`combat3-metabolism-s2`, `drops-backpack-s9`, `drops-backpack-s21`, `hackcrate-hackprogress`, `hackcrate-loot`,
`inv2-corpsepair-s3`, `inv2-sash-s28`, `physics-corpse-settle`, `spawns-unsaved-s4`, `vehicles2-horseupdate`,
`vehicles2-ramleave`, `world-paint`. Their food `dataFloat` can't match: vanilla's per-job f32 rounding
(0.86–1.33× the elapsed time) follows its wall-clock `foodSpoilingBudgetMs` and frame times, which these
captures did not record.

Older single-purpose captures (not in this folder): `out/tap/25675327-realclient` (real-client walk,
capdiff reference), `out/capdiff/realclient.jsonl` (real client on rsf-server, M1).

## Data for the full gate (copy from the Windows box)

The corpus parts are Windows/corpus only, not runnable on the Linux devbox until copied.

`task replay` / `task replay:new` need these sessions; copy into `out/` (whole directories):
- `out/corpus/2026-10-24-vanilla-build-realclient-1/`, `…-2/` (b1, b2)
- `out/corpus/2026-10-27-vanilla-m5-realclient-1/` (m5: tap.jsonl + server.log)
- `out/corpus/2026-10-19-vanilla-gather-realclient/` (gather) and 25675327's data:
  `out/m2/proceduralmap.1000.12345.289.{map,sav}`, `out/truth/25675327/`,
  `out/physics/25675327/colliders.bin`, `out/building/25675327/` (placement.json, extra.json)
- 26139947 defaults, already on Linux (`task truth m2:sav bake:all`): `out/m2-26139947/`,
  `out/truth|physics|building|combat|climate|occlusion/26139947/`

Ignored tests (`task server:vanilla`) additionally read `out/tap/25675327/tap.jsonl`,
`out/tap/m2-vanilla/`, `out/tap/m2-spectator/`, `out/maps/proceduralmap.1000.12345.289.map`.
