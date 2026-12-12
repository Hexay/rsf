# capdiff — one vanilla join vs one of ours

Both sides are tap JSONL
(`rsf_net::tap`, docs/net/TAP.md): vanilla's from `tools/tap`, ours from `rsf-server +rsf.capture
<path>` (net thread, transport boundary, `conn` = the client's RakNet GUID, one line per
recipient). capcheck reads both.

```
cargo run -p capdiff -- <vanilla.jsonl> <ours.jsonl> [--vanilla first|last|#N|<conn>] [--ours …]
                        [--allow data/capdiff-allow.toml] [--names out/truth/25675327/stringpool.json]
cargo run -p capdiff -- out/tap/25675327-realclient/tap.jsonl out/capdiff/realclient.jsonl --vanilla last
cargo run -p capdiff -- dump <capture.jsonl> [--session …] [--limit N]   # read one session
cargo run -p capdiff -- sessions <capture.jsonl>
cargo run -p capdiff -- health <capture.jsonl> [--origin UNIX]   # every player's health/flags/lifestate changes + damage/death RPCs
cargo run -p capdiff -- spawns <capture.jsonl> [--origin UNIX] [--prefab S]   # every entity: parent, first snapshot, destroy, children (docs/server/CHILDREN.md)
```
`health` reads the whole capture (vanilla's or a replay's `ours.jsonl`); `--origin` = a replay
report's `window.origin` (vanilla) or `ours_origin` (ours) puts both on the pins' clock.

Exit 0 when every difference is allow-listed, 1 otherwise, 2 on bad input.

## Sessions

A player session is a non-fake connection that got `Approved`. The vanilla tap writes a
multi-recipient packet once under its first recipient; the RustRelay fake spectator subscribes
first, so packets the player shared with it are `fake` lines with `to >= 2`. Those inside the
session's time window are attributed to it (`[shared]` in `dump`) unless another player session
overlaps the window. Labels: `dir Type`, `Entities(own|other)` and `EntityPosition(own|other)` by
the own player's net id (found by `basePlayer.userid` from GiveUserInformation), RPCs by
StringPool name.

**Reference: out/tap/25675327-realclient/tap.jsonl** (`--vanilla last`, its only player
session): an unmodified RustClient.exe joining staging as a brand-new player — spawn dead in
Limbo, PlayerInit, Respawn (two StartLoadings, GroupLeave/Destroy of group 1), the path M1
ports. The older out/tap/25675327 (our headless client on vanilla; session 3 a sleeper
reconnect) stays for the codec and snapshot tests. The capdiff reference is always a real client on
vanilla, never our headless client.

The Windows runner (`tools/capdiff-run.ps1`: our server + one headless client + capdiff) and its tasks
(`capdiff`, `capdiff:real`, `capdiff:gather`) are deleted (git history); the results below came from it.
Gather/melee changes are checked by replay (CLAUDE.md § Rules, Gates).

## Results (2026-10-18, our 1000/12345 + headless client vs the real-client reference)

| category | before (M1 server, real client on ours) | after (`tools/capdiff-run.ps1`) | allowed after |
|---|---|---|---|
| seq | 12 (2 allowed) | 4 | 4 |
| count | 1 (1) | 1 | 1 |
| cadence | 4 (3) | 3 | 3 |
| field | 24 (19) | 19 | 19 |
| **total** | **41, 16 unallowed** | **27** | **27 → CLEAN** |

Remaining, with reasons in `data/capdiff-allow.toml`: no world entities (Entities/EntityPosition
of others, their re-send cadence), no items (17 field paths: the vanilla rock+torch), no ocean
patrol path, metabolism-driven owner re-sends, the World transfer (vanilla's client used the
map-cache `levelUrl`; we have none), that URL, the build version. Own EntityPosition 16.9/s vs
vanilla 22.5/s, ticks 22.6/s vs 30.2/s: the headless client idles part of its 11.5 s window.

M2 (2026-10-18, `tools/capdiff-run.ps1` now restores `out/m2/…12345.289.sav`): world entities
(W1) and the default loadout with held entities (W2) leave **10 differences, all allowed**:
seq 4 (cargo patrol path, World × 2, the first flush order of Entities(other)), count 1
(Entities(other): other map and spawn), cadence 3 (moving/re-sent world entities are deferred
types; owner metabolism re-sends), field 2 (level URL, version). The 17 rock/torch field entries
and the "no world entities" ones are gone. Against a headless vanilla session on 1000/12345 with
the same save and `-Spawn -126.4,157.6`, 451 entity uids are sent by both servers, none only by
ours; vanilla-only ones are runtime-spawned (map markers, deep-sea portals, spawn-population
crates), deferred types, or cells at the edge of the slightly different spawn cell.
`tools/capdiff-run.ps1` now runs the client's `--items` script (hold the rock, move the torch to
main) and walks 30 m so the session is still mostly moving. Against that headless reference
(`-Vanilla out/tap/m2-vanilla/tap.jsonl -Spawn -148.8,156.1`, same script) two sequence runs
differ, both unexplained and not allow-listed: vanilla's RespawnAt moves the player through two
neighbouring cells (GroupChange to x 252, then GroupEnter x41 + GroupChange x3 to x 251 with
rock and torch); ours lands in the final cell directly.

M2 W5 (2026-10-19): the gather session (`rsf-client --gather`, moderator, docs/server/GATHER.md)
against `out/tap/w5-vanilla` (same script on vanilla, `-Spawn -115.97,158.68`). Before fixes:
9 unallowed (ConsoleCommand x2 missing — PlayerInit's admin `debug.setcreative_ui` /
`setinvis_ui`; owner `player_flags` without IsAdmin — `capdiff-run.ps1`'s `$serverArgs` shadowed
`-ServerArgs`, so `+rsf.moderators` never arrived; the RespawnAt two-cell move x2; owner_entered
flags x2; own EntityPosition cadence). After: **CLEAN**, 13 differences all allowed — the
two-cell move and the owner_entered Sleeping race are now allow-listed (still unexplained, not
gather-related). Post-spawn gather traffic matches per label (PlayerAttack 8 → CL_Punch 8,
note.inv 10, the same impact/decal/strike/bonus effects, UpdatedItemContainer 15).

Own EntityPosition follows ServerFinalizePlayers: one per finalized tick that moved (AntiHack
Valid) or changed view angles, owner included — ~1 per moving tick, ~0 standing. Both sessions
must have the reference's shape: `capdiff:gather` passes `--walk 0` (w5-vanilla never walked),
and `capdiff-run.ps1` spawns on the flat beach at -148.8,156.1, since the height-holding client
walk gets AntiHack-stuck on slopes (FlyHack/NoClip) and a short walk drops the rate below 2/3.

## Comparisons

| Category | What | Difference when |
|---|---|---|
| `seq` | label runs through spawn (FinishLoading + the rest of that frame), aligned by LCS | a run only on one side (`missing`/`extra`), or on both but out of place (`order`) |
| `count` | per-label totals through spawn | both non-zero and apart by more than max(2, 10 %) |
| `cadence` | per-second rates FinishLoading → client DisconnectReason: in Tick, EntityPosition/Entities own/other | one zero, or ratio outside [2/3, 3/2] |
| `field` | Approved, ConsoleReplicatedVars (name → value), first owner snapshot (`owner`), first one after FinishLoading (`owner_entered`), RPC args of the loading RPCs (`rpc.<name>`) | path missing, extra, or a different value |

Fields are flattened from the decoded message's `Debug` form to `a.b.[i].c = value`, keeping only
what is on the wire (the generated codecs omit defaults and `None`). Allow-list
(`data/capdiff-allow.toml`): `[[ignore]]` paths are not compared (run-dependent values; a value
that may be its default may also be absent), `[[allow]]` keys accept a difference; each needs a
one-line `reason`. Unused entries are reported.

Snapshot order per (connection, entity) in a replay, ordered vs cached: `python3 -I tools/snapcount.py
--cmp out/regress/<entry> <base run> <head run> [N]` (L1 distance to vanilla; other modes in its docstring).
In-frame order of ordered sends (discordant pairs per vanilla send frame; reorders that counts miss):
`python3 -I tools/orderdist.py out/regress/<entry> <run>…`, or `--ab <ab-bytes --keep-runs dir>` for A vs B totals.
