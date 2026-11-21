# botfarm repro — a warm vanilla for scripted vanilla-vs-ours checks

`botfarm repro` keeps one staging vanilla running (botfarm's tap-run boot, bigmap by default)
and, per `run`, records one scripted bot window on it and replays that window against ours —
the same save / markers / slice / replay a botfarm scenario does (docs/net/BOTFARM-RUN.md
§ What one run does), minus the boot and the random loop.

```
task repro:up -- [--probes data/probes.toml] [botfarm flags: --world --port --colliders …]   # background, ~minutes
task repro:run -- data/repro/box-open.txt [--reset] [--duration 120] [--rally x,z]
target/sim/botfarm repro status
task repro:down                     # always, when done: the install is shared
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
  `replay/ours.end.sav`, `replay/idmap.json`: docs/net/REPLAY.md § World-state diff). Prints the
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
- `run --segment K`: vanilla checkpoints every K s inside the window (botfarm's `--segment`:
  `seg-<k>.sav` + `segments.json` in `r<n>/`); `regress pin` keeps them, and
  `replay regress checkpoint` replays from one (docs/net/REPLAY.md § Checkpoints).
- `down` writes tap-run's stop file (it stops the server and undeploys the mod).

## Sharing one vanilla between agents

Wrap every `up`, `run` and `down` in `flock -o out/botfarm/repro.lock task repro:… -- …`.
`-o` closes the lock fd before exec: without it the fd is inherited by tap-run, RustDedicated and
VBCSCompiler, which outlive the command, so the lock stays held. `repro status` before `up`: reuse
a running vanilla; `down` only when no other agent still needs it. An agent with its own install
and port sets `BOTFARM_REPRO_RUN=<name>` (state in `out/botfarm/<name>/`, lock of its own).

## Scripts

One step per line, `#` comments (`crates/rsf-client/src/bot/script.rs`):
`only <bot> <step>` (that step for bot index `<bot>` alone, under `up --bots N`; e.g.
`data/repro/car-calf.txt` places 3 bots apart) · `template <name>` (any bot template: `siege`,
`box_loot`, …) · `teleport <x> <z>` ·
`give <itemid> <amount>` · `drop <itemid> <amount>` (ItemCmd drop) · `console <command…>` · `box`
(place a wooden box) · `open` (open the nearest storage container, end loot) · aimed at a prefab
file name (`script_ent.rs`): `place <itemid> <prefab> [ahead]` (DoPlace on the ground),
`socket <itemid> <prefab> <target prefab> <socket>` (DoPlace onto the nearest target's female
socket), `spawn <prefab> [ahead] [x z]` (`entity.spawn`, at (x, z) on the terrain when given), `wet <prefab> <x> <z> <radius> [dry]`
(teleport onto dry ground `dry` m (6) from the sea floor point nearest (x, z), spawn the prefab on that floor: a water pump;
bigmap's steep coasts are monuments' Prevent_Building, where wires are refused: `rsf-physics coast` lists clear spots), `flat <x> <z> <radius>` (teleport to the
flattest dry 14 m square), `beside <prefab>` (admin teleport 1 m past the nearest one, out from its parent, eyes at its
height: a quarry's fuel storage and switch), `front <prefab> <dist>` (admin teleport `dist` m along its forward,
facing it: a seat's mount distance/LOS), `clear <radius>` (`entid kill` every root non-player entity in view
within it: ores, trees, animals in a deployable's SphereCheck), `fill <prefab> <itemid> [amount]` (loot it, move the stack in; `fuel <heli> …` opens a heli's fuel by RPC_OpenFuel),
`rpc <prefab> <Type.Method> [id]` (no-arg RPC on the nearest one), `rpcs <prefab> <Type.Method> <text…>`
(one string argument per word, `""` = empty), `rpci <prefab> <Type.Method> <i32> [0|1]` (a trailing Bool when given), `rpcx <prefab> <Type.Method> <hex>`
(raw argument bytes: a `msg.read.Proto<T>()` body hand-encoded, e.g. `data/repro/io-clock-alarm.txt`), `deploy <itemid> <prefab>` (`script_deploy.rs`: a slot
deployable onto the nearest target by `Deployer.DoDeploy`, e.g. `io-storage-monitor.txt`), `hose …` (`wire` with the hose tool),
`wire <out prefab> <out slot> <in prefab> <in slot>` (`script_wire.rs`: wields the wire tool,
`RPC_WireStarted` at the output, `RPC_MakeConnection` from the input; the line runs bounds centre
to bounds centre in the output's space, full Euler rotation, a child under its parent's; e.g.
`data/repro/cctv-wired.txt`) · `drive <prefab> <ms> [buttons]` (mount the nearest, hold the
`InputState` buttons, default FORWARD = 2, then dismount; `data/repro/drive.txt`) · `wait <ms>` ·
`joined [ms]` (with `up --bots N`: idle until every bot's join has finished, at most `ms`, 60000;
joins start 2.5 s apart, so a step meant for all bots at once goes after it) ·
`god` (the bot joins with `global.god` "True" in ClientReady's info: `IsGod` for the owner bot;
vanilla's `GetBool` is `bool.TryParse`, so "1" reads false).
Examples in `data/repro/`. `run --keep-bodies` skips the `rsf.clearbodies` before the start save,
so an earlier run's corpses, bags and drops start the window as saved bodies (`data/repro/drops.txt`).

`data/repro/siege.txt` = `template siege`: foundation, deploy a ballista or mortar, mount, aim,
switch ammo, reload, fire, `ballistagun.reload` / `cannon.adminfire`, dismount. Run with
`--probes data/probes.toml` on `up` to pair the gun's probes (docs/net/PROBES.md; status in
docs/server/VEHICLES.md § Siege guns); `--probes data/probes.auto.toml` arms every ported fn.
`run`'s report.txt ends in `== triage`: each cause's first differing fn and an offline repro.

## Timing (2026-11-03, staging 26139947, bigmap, warm)

`up` 25 s once. Per `run`: reset 0.1–0.4 s, save 0.6, capture 1.7, replay 4–7 s, plus play:
`box-open` 14 s total (0/18 actions differ); `template siege` 25–30 s when it fails fast, 128 s
when the template walks its three relocation rounds (play 86 s, replay 40 s). `task repro:run`
adds cargo's up-to-date check (~1 s; a rebuild of ours when it changed).
2026-11-20 (own install clone, port 29760): `up` 45–69 s with the post-load wait (14–19 s of it)
against 67 s with the old fixed 15 s; capture 0.3 s (`rsf.flush`) instead of 1.7 s, so `box-open`
8.6–14.8 s (was 13.2–13.6 s), `animals` 115–118 s (was 124–128 s; replay variance dominates).

## Limits

- Without `--reset` entities and the sleeper (position, inventory) carry over. The corpse
  `killplayer` leaves and anything the bot did not see spawn stay (they despawn on their own).
- A template's own retries (siege's far-spot rounds) set the play time; `--duration` caps it.
- The bots' seed = run number (templates' RNG differs per run); `run --seed S` fixes it.
- Linux only (web RCON, process groups).
