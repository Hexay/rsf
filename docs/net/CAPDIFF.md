# capdiff — one vanilla join vs one of ours

Step 3b of the parity tooling (research/11-parity-tooling.md §6). Both sides are tap JSONL
(`rsf_net::tap`, docs/net/TAP.md): vanilla's from `tools/tap`, ours from `rsf-server +rsf.capture
<path>` (net thread, transport boundary, `conn` = the client's RakNet GUID, one line per
recipient). capcheck reads both.

```
pwsh -File tools/capdiff-run.ps1                    # our server + one headless client + capdiff
cargo run -p capdiff -- <vanilla.jsonl> <ours.jsonl> [--vanilla first|last|#N|<conn>] [--ours …]
                        [--allow data/capdiff-allow.toml] [--names out/truth/25675327/stringpool.json]
cargo run -p capdiff -- dump <capture.jsonl> [--session …] [--limit N]   # read one session
cargo run -p capdiff -- sessions <capture.jsonl>
```

Exit 0 when every difference is allow-listed, 1 otherwise, 2 on bad input.

## Sessions

A player session is a non-fake connection that got `Approved`. The vanilla tap writes a
multi-recipient packet once under its first recipient; the RustRelay fake spectator subscribes
first, so packets the player shared with it are `fake` lines with `to >= 2`. Those inside the
session's time window are attributed to it (`[shared]` in `dump`) unless another player session
overlaps the window. Labels: `dir Type`, `Entities(own|other)` and `EntityPosition(own|other)` by
the own player's net id (found by `basePlayer.userid` from GiveUserInformation), RPCs by
StringPool name.

**Reference session: `--vanilla last`** (session 3 of out/tap/25675327): a reconnect to the
sleeper, so vanilla's PlayerInit sends an alive, sleeping player straight away — the model M1
spawns with. Session 2 (`first`) is a brand-new player: spawn dead in Limbo, PlayerInit,
Respawn (two StartLoadings, GroupLeave/Destroy of group 1); M1 does not port that path.

## Results (2026-10-18, our 1000/12345 vs vanilla session 3)

| category | before fixes | after fixes | allowed after |
|---|---|---|---|
| seq | 12 | 4 | 4 |
| count | 1 | 2 | 2 |
| cadence | 4 | 3 | 3 |
| field | 108 | 37 | 37 (14 ignore entries applied too) |
| **total** | **125 (0 allowed)** | **46** | **46 → CLEAN** |

The remaining 46 are listed with reasons in `data/capdiff-allow.toml`: no world entities, no
items (32 of the field paths are the vanilla rock+torch), no ocean patrol path, sleeper-only
`updateditemcontainer`, metabolism-driven re-sends, Facepunch map-cache URL, build version, World
packet count of a bigger map. capcheck on our capture: 941/942 byte-exact; the one is the
client's first Tick, encoded against its NaN baseline with x = 0, which a default-baseline
re-encode omits.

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
