# botfarm repro — a warm vanilla for scripted vanilla-vs-ours checks

`botfarm repro` keeps one staging vanilla running (botfarm's tap-run boot, bigmap by default)
and, per `run`, records one scripted bot window on it and replays that window against ours —
the same save / markers / slice / replay a botfarm scenario does (docs/net/BOTFARM-RUN.md
§ What one run does), minus the boot and the random loop.

```
task repro:up -- [--probes data/probes.toml] [botfarm flags: --world --port --colliders …]   # background, ~minutes
task repro:run -- data/repro/box-open.txt [--reset] [--duration 120] [--rally x,z]
target/sim/botfarm repro status
task repro:down                     # always, when done
```

- `up` waits (30 min max) while any RustDedicated from the install runs, boots tap-run in its own
  process group, waits out the save's post-load work (`rsf.postload`, ≤ 15 s; its progress lines
  are in `up`'s output; BOTFARM-RUN.md § What one run does), copies the `.map`, computes rally spots, writes `out/botfarm/repro/state.json`
  (tap-run pid, RCON port, the `up` flags, map, run counter, placed entity ids). Other botfarm
  flags pass through (`config.rs`); the bot is `76561190000000000`, an owner
  (`up --bots N`: N bots from `…000` on, all running the script, e.g. `data/repro/relations.txt`).
- `run`: `--reset` first (one RCON connection: vanilla resets a burst of them) kills with
  `entid kill` every entity earlier runs' scripts placed (net id above the newest in view after
  the join, not a player/NPC) and the bot with `killplayer` (`entid` refuses players; each join
  adds a kit, so a kept sleeper's inventory fills up and `giveid` fails "inventory full"); the bot
  then joins dead and respawns inside the window. Then `server.save` → `r<n>/window.sav`, `rsf.mark start-<n>`, `rsf-client bot --bots 1
  --script <file>` (joins, kit, rally teleport, the steps, leaves alive), `rsf.mark end-<n>`,
  `rsf.mark save-end-<n>` + `server.save` → `r<n>/window.end.sav`, slices, `replay … --from-mark
  start-<n> --to-mark end-<n> --save r<n>/window.sav --save-end r<n>/window.end.sav` (also
  `replay/ours.end.sav`, `replay/idmap.json`: docs/net/replay/STATEDIFF.md § World-state diff). Prints the
  script steps with vanilla's toasts/errors and the window's rejected calls (coverage.jsonl), the
  replay's per-connection totals and top causes, and wall time per phase. Outputs:
  `out/botfarm/repro/r<n>/` (bots/, replay/, replay.log, tap/coverage slices; `n` continues past
  existing dirs across `down`/`up`, the window's markers keep the session count).
  The rally is `--rally x,z`, else the rallies file's first spot (with one group rsf-client would
  take the last, next to Harbor on bigmap).
- A window worth keeping (a fix it shows): `task regress:pin -- out/botfarm/repro/r<n> <name>`
  (docs/net/REPLAY.md § Regression set); `r<n>` is overwritten by the next `up`'s runs.
- `repro:run` rebuilds `replay` (ours, in-process) first, so the loop is: edit ours → `task repro:run`.
- `run --probes F`: re-arms vanilla's probes to F over RCON (`rsf.probes`, no restart) and saves F
  in the `up` flags for this and later runs (docs/net/PROBES.md § Re-arming a running vanilla).
- `run --no-replay`: records the window only (a probe capture never reads ours' replay).
- `run --segment K`: vanilla checkpoints every K s inside the window (botfarm's `--segment`:
  `seg-<k>.sav` + `segments.json` in `r<n>/`); `regress pin` keeps them, and
  `replay regress checkpoint` replays from one (docs/net/REPLAY.md § Checkpoints).
- `down` writes tap-run's stop file (it stops the server and undeploys the mod).

## One vanilla per agent

Each agent runs its own install clone and port (docs/net/FIX-AGENT-BRIEF.md § Vanilla): `up --server-dir <clone>
--port <p>` with `BOTFARM_REPRO_RUN=<name>` (state in `out/botfarm/<name>/`), every `up`/`run`/`down` under
`tools/locked.sh vanilla task repro:… -- …`, never a raw `flock`.

## Scripts

One step per line, `#` comments (`crates/rsf-client/src/bot/script.rs`):
`only <bot> <step>` (that step for bot index `<bot>` alone, under `up --bots N`; e.g.
`data/repro/car-calf.txt` places 3 bots apart) · `template <name>` (any bot template: `siege`,
`box_loot`, …) · `teleport <x> <z>` · `walk <x> <z>` (on the terrain at walking speed, no teleport, so
vanilla's subscription changes by cell crossing, not Teleport's reload; dry ground only, the bot does not swim) ·
`give <itemid> <amount>` (waits for the container update) · `drop <itemid> <amount>` (ItemCmd drop) · `console <command…>` · `box`
(place a wooden box) · `open` (open the nearest storage container, end loot) · aimed at a prefab
file name (`script_ent.rs`): `place <itemid> <prefab> [ahead] [x z [y]]` (DoPlace on the ground, at (x, z) when given, at height y when given: a boat station's netting),
`socket <itemid> <prefab> <target prefab> <socket>` (DoPlace onto the nearest target's female
socket), `onto <itemid> <prefab> <foundation prefab> [dist | z=<m off its centre>]` (`script_deploy.rs`: stand on the nearest foundation, or on the
ground `dist` m from its centre, DoPlace on its top: a tool cupboard, which wants construction), `hold <itemid> <ms>` (wield a planner item, StartDurationPlace, stand
still: before the `place` of a hold-to-place deployable, `shelter-place.txt`), `spawn <prefab> [ahead] [x z]` (`entity.spawn`, at (x, z) on the terrain when given), `wet <prefab> <x> <z> <radius> [dry]`
(teleport onto dry ground `dry` m (6) from the sea floor point nearest (x, z), spawn the prefab on that floor: a water pump;
bigmap's steep coasts are monuments' Prevent_Building, where wires are refused: `rsf-physics coast` lists clear spots), `flat <x> <z> <radius>` (teleport to the
flattest dry 14 m square), `beside <prefab>` (admin teleport 1 m past the nearest one, out from its parent, eyes at its
height: a quarry's fuel storage and switch), `front <prefab> <dist>` (admin teleport `dist` m along its forward,
facing it: a seat's mount distance/LOS), `clear <radius>` (`entid kill` every root non-player entity in view
within it: ores, trees, animals in a deployable's SphereCheck), `animals <radius>` (the same for animals alone), `strict` (from here
the first step that lacks its target, item or effect ends the script with `SCRIPT STOPPED at step …`: `script_need.rs`), `try <step…>` (such a step is logged as `SCRIPT STEP FAILED at step …` and the script goes on),
`need <prefab> [within]` (one stands that near, within 2 s), `lacks <itemid>` (the inventory holds none, within 2 s), `stand <m>` (how near the later steps walk up to a target, default 1.5: a gate's deploy volume reaches that far), `hurt <itemid> <prefab> [n] [centre|at=x,y,z]` (`swing` that must lower its health), `fill <prefab> <itemid> [amount] [slot]` (loot it, move the stack in, onto `slot` when given: a swap if occupied; `fuel <heli> …` opens a heli's fuel by RPC_OpenFuel),
`self <Type.Method> <args…>` (`script_self.rs`: an RPC on the bot's own player; `uid:<itemid>`, `held:<itemid>` its entity, `i32:<n>`, `u32:<n>`, `bool:<0|1>`, `str:<word>`, `at:<dx>,<dy>,<dz>` off its position, `vec:<x>,<y>,<z>`, `net:<prefab>` the nearest such entity's id (`net:self` the bot's own), `sent:<prefab>` the newest one's id among all the server sent, however far, `to:<prefab>` the unit vector from the bot's eyes to 1 m above it, `hex:<raw>`, `bytes:<hex>` with its length in front, `crc:<prefab>` the content crc the nearest one last synced (a sculpture's file, `accept-pictures-1.txt`); `data/repro/everyday.txt`, `gestures.txt`, `item-menu.txt`),
`heldargs <itemid> <Type.Method> <args…>` (wields the item, the same RPC on its held entity; `data/repro/wallpaper.txt`),
`shoot <weapon itemid> <ammo itemid> <m/s> <prefab> [bone]` (from where it stands, one `CLProject` at the nearest one and its hit, on that StringPool bone: a human NPC's hit needs one; `data/repro/accept-commands-1.txt`),
`rpca <prefab> <Type.Method> <args…>` (the same RPC on the nearest one, also `looted:<n>`, the open loot's n-th item, and `phone:<prefab>`, that phone's number, or the newest sent one's when none is near (a mobile phone in another's hand); `data/repro/accept-everyday-2.txt`),
`say <command…>` (a console command, `uid:<itemid>`, `net:<prefab>` and `sent:<prefab>` words replaced by the id), `facing <prefab>` (looks at the nearest one),
`as <bot>` (the lines from here on are that bot's), `move <itemid> <main|belt|wear|worn|loot|itemid>[:<slot>[:<amount>]] [loot]` (one MoveItem of the whole stack, or `amount` of it (slot -1: any), into a container, an item's contents or, `worn`, the worn backpack's, onto `slot` when given, with the open loot kept; `loot1` is the open loot's second container (a car lift's modules), `loot2` its third; a last `loot` takes the item from there),
`itemcmd <itemid> <command>` (ItemCmd of the first one, ours before the open loot's, contents included; `study <itemid>` = its study),
`rpc <prefab> <Type.Method> [id]` (no-arg RPC on the nearest one), `rpcs <prefab> <Type.Method> <text…>`
(one string argument per word, `""` = empty), `rpci <prefab> <Type.Method> <i32> [0|1]` (a trailing Bool when given), `rpcx <prefab> <Type.Method> <hex>`
(raw argument bytes: a `msg.read.Proto<T>()` body hand-encoded, e.g. `data/repro/io-clock-alarm.txt`), `rpch <itemid> <Type.Method> <target prefab> <hex>` (wield the item, call its held entity's RPC with the nearest target's net id, then the bytes), `deploy <itemid> <prefab>` (`script_deploy.rs`: a slot
deployable onto the nearest target by `Deployer.DoDeploy`, e.g. `io-storage-monitor.txt`), `hose …` (`wire` with the hose tool),
`wire <out prefab> <out slot> <in prefab> <in slot>` (`script_wire.rs`: wields the wire tool,
`RPC_WireStarted` at the output, `RPC_MakeConnection` from the input; the line runs bounds centre
to bounds centre in the output's space, full Euler rotation, a child under its parent's; e.g.
`data/repro/cctv-wired.txt`) · `drive <prefab> <ms> [buttons]` (mount the nearest, hold the
`InputState` buttons, default FORWARD = 2, then dismount; `data/repro/drive.txt`) · `press <buttons> <ms> [mouse x] [mouse y]`
(stands still with them held, that `mouseDelta` in every tick: a helicopter's roll and pitch; `data/repro/fishing.txt`) · `ride <prefab> <x> <y> <z> <ms> [m/s]`
(`script_ride.rs`: teleport to a point in its space, past 40 m to any the server sent, as `need` finds it, then tick there under the parent it gets, standing or
walking to and fro; `data/repro/ship-ride.txt`) · held state
(`script_hold.rs`): `wield <itemid>` (held until another step wields or holsters), `mount <prefab>`
(seated on the nearest one until `dismount`; e.g. `data/repro/mlrs.txt`), `dismount`, `kill <prefab>`
(`entid kill` of the nearest one: a patrol heli that would hurt later runs' bots) · prefab lookup
(`script_ent.rs` `nearest`): within `NEARBY`, else, seated, anywhere in the client's cache (a seated
bot's own position is mount-local), else a global entity however far (network group 0: a hackable
crate, the clan manager); `rpc` steps called seated or at a far global skip the approach · `wait <ms>` ·
`joined [ms]` (with `up --bots N`: idle until every bot's join has finished, at most `ms`, 60000;
joins start 2.5 s apart, so a step meant for all bots at once goes after it) ·
`strict` (from here on a step that lacks its target, item or effect ends that bot's script) · `try <step>` (its failure is logged,
the script goes on) · `need <prefab> [within]` · `flag <prefab> <mask> <0|1>` (its `BaseEntity.Flags` bits as sent) · `stand <m>`
(distance steps approach to) · `meet <n> [bots]` (the n-th barrier, from 1: opens when `bots` of them, all by default, are there) · `heldrpc <itemid> <Type.Method> [ms]`
(no-arg RPC on the wielded item's entity, then `ms` idle; `data/repro/common-actions.txt`) ·
`god` (the bot joins with `global.god` "True" in ClientReady's info: `IsGod` for the owner bot;
vanilla's `GetBool` is `bool.TryParse`, so "1" reads false).
Examples in `data/repro/`. `run --keep-bodies` skips the `rsf.clearbodies` before the start save,
so an earlier run's corpses, bags and drops start the window as saved bodies (`data/repro/drops.txt`).

`data/repro/siege.txt` = `template siege`: foundation, deploy a ballista or mortar, mount, aim,
switch ammo, reload, fire, `ballistagun.reload` / `cannon.adminfire`, dismount. Run with
`--probes data/probes.toml` on `up` to pair the gun's probes (docs/net/PROBES.md; status in
docs/server/VEHICLES-SIEGE.md § Siege guns); `--probes data/probes.auto.toml` arms every ported fn.
`run`'s report.txt ends in `== triage`: each cause's first differing fn and an offline repro.

## Reach

Which ported fns any recording reaches, to aim new scripts at the rest. Every `repro run` (and botfarm
scenario) replay writes `r<n>/replay/coverage.json` (`RSF_COVERAGE`: the `#[hit]` bits, docs/net/replay/REGRESS.md
§ Selective gate; reached or not, no call counts). `target/sim/porttags reach [--run NAME] [--extra DIR]…`
joins one full regress run's per-entry files (`out/regress/<entry>/<run>/coverage.json`, default the
`last-*` run present in the most entries; a full regress is the nightly's or a gate's, never re-run for this)
with every coverage.json under each `--extra` dir (e.g. `out/botfarm/repro`), and writes
`out/coverage/reach.tsv` (tag, recordings hitting it, module, site, their names) and `reach-summary.txt`
(reached / never reached per rsf-server module). A fn reached on vanilla's side but not ours is a port
bug, not a gap: compare with a `--probes data/probes.auto.toml` capture's probe.jsonl.

## det-twice

A capture is det-twice when two captures of it agree on the replay's pins (`replay/pins.json`: the
same uids, start pose seen or not, step count and every step's `tt`) and on the per-send frames (each
out record's `sf` relative to the run's first, in order, per message type). Live `repro run`s never
do: the world, AI and join frames follow wall time, so the same script twice gives different uids
and step times. Det vanilla does (docs/net/TAP.md § Deterministic mode): record the bot once
(`RSF_DET_INPUT=record`), then two runs with `RSF_DET_INPUT=replay:<A>/det-input.bin` and the same
FRAMES, `rsf.mark start-1` over RCON once det.jsonl has its `start` line and `end-1` after the bot
leaves, `RSF_DET_START_SAVE=1`'s det-start.sav as `window.sav`. Those two are the pair; the
replay-mode tap leaves out the live client's withheld packets (`InputLock.Withheld`), so the capture's
input is the recording's. Seen to differ between the pair: only `app.serverid`'s ConsoleReplicatedVars
value. Example: `livestock-npcsub-det` (`data/repro/npc-subscribe.txt`, research/ai/livestock.md
§ Open).

## Timing

`up` ≈1 min once; a `run` ≈10–120 s (play time dominates; `task repro:run` adds cargo's up-to-date check).

## Limits

- Without `--reset` entities and the sleeper (position, inventory) carry over. The corpse
  `killplayer` leaves and anything the bot did not see spawn stay (they despawn on their own).
- A template's own retries (siege's far-spot rounds) set the play time; `--duration` caps it.
- The bots' seed = run number (templates' RNG differs per run); `run --seed S` fixes it.
- Linux only (web RCON, process groups).
