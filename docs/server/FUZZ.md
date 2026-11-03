# tools/fuzz — robustness fuzzer (ours only)

Junk and adversarial client input against **our** server, in-process, with no vanilla oracle:
it looks for panics, aborts, slow steps, unbounded growth, broken server-state invariants, and
a valid packet getting kicked after junk. Parity is `tools/replay`'s job; this is "does it
survive". Part of the botfarm (`docs/design/BOTFARM.md`).

```
task fuzz -- --seconds 300 --jobs 3          # sim mode (3 worker processes) + raknet mode
cargo run -q --profile sim -p fuzz -- run --seconds N [--jobs 2] [--seed 1] [--world real|synthetic]
          [--slow-ms 100] [--mode sim|raknet|all] [--out out/fuzz]
fuzz repro out/fuzz/<sig>/case.json          # replays one case; exit 1 while it still fails
fuzz raknet-repro out/fuzz/raknet-<sig>/case.json
fuzz batch --seed S [--log ops.jsonl]        # one seed's Sim, stats on stdout
fuzz seeds                                    # rebuilds out/fuzz/seeds.jsonl from the corpus (optional)
FUZZ_TRACE=1 fuzz repro …                     # steps of 10 ms+ and panic backtraces on stderr
```
Exit 0 clean, 1 failures (`out/fuzz/report.md`, `report-raknet.md`), 2 bad input.

## Sim mode

- **World:** `real` = the staging build's map + vanilla `.sav` + truth + colliders, as
  `task replay:new`; `synthetic` = the unit tests' world (`rsf_server::testing`: no physics, a
  handful of items and entity types, so RPCs of absent types land on whatever exists). The
  default is `real` when its `out/` files exist, else `synthetic`. Loaded once per process; every Sim gets
  a clone (`world.rs`). Gotcha: `Physics.world` is an `Arc` shared by every clone, so each new
  Sim clears its dynamic colliders (`PhysicsWorld::clear_dynamics`) — without that, colliders of
  dropped Sims piled up and the spawn tick at 60 s went from 45 ms to 300 ms in one process.
- **Harness:** the lockstep loop of `tools/replay/src/fast.rs` (`runner.rs`): `NetEvent`s in,
  `Sim::step` through every deadline, no RakNet. A seed is one Sim and up to 40 episodes;
  everything run is recorded as a case (`case.rs`), so a failure replays without the generator.
  `Join` and `Probe` build their ticks from the server's own state at run time.
- **Episodes** (`generate/mod.rs`): join → (admin gives from a kit of items with handlers) →
  1–23 junk ops → probe → disconnect; or before any handshake / from a never-connected conn;
  dead or wounded (`Kill`); after disconnect (the sleeper stays); two players aiming at each
  other's entities. Half the episodes are admins (`+moderatorid`), sharing six SteamIDs, so
  reconnects into sleepers and "already connected" happen too.
- **Seeds:** synthesized always (`synth.rs`: a valid packet of every client→server layout from
  rsf-net's encoders, and two valid-shaped samples of every surface RPC tagged with its declaring
  type), plus corpus packets when `out/corpus` exists (`seeds.rs`: a few samples per message
  type, RPC name and console command from every `tap.jsonl`, with the vanilla target's prefab).
- **Junk** (`generate/junk.rs`): seeds retargeted at our entity of the same prefab or declaring
  type / own player / id; byte mutations
  (bit flips, truncation, extension, edge ints/floats, length prefixes, splices); id swaps
  (u64 windows that look like ids ← our item, container and entity ids); real RPCs on entities
  of another type, or renamed; equip-then-use sequences on our own held items (surface or corpus
  RPCs of that prefab); junk ticks (NaN/inf/huge position, eye, aim, model state, active item,
  parent, delta) delta-encoded against the server's `lastReceivedTick`; console commands (ours,
  the corpus's, the surface's 2394) with junk or typed edge args; floods (up to 3000 in one
  step); reordered/duplicated bursts; raw garbage; oversized RPC args and console lines.
- **Surface** (`generate/surface.rs`): `data/surface/<build>/surface.json`'s read sequence per
  RPC, filled valid-shaped (our ids, small numbers) or adversarial (edges, NaN, 70 KB strings,
  junk proto fields), aimed at an entity whose type chain has the RPC's type; RPCs our server
  handles are drawn 70% of the time. "Handled" = the RPC's id or name appears as a literal in
  `crates/rsf-server/src` (`handled.rs`; `fuzz batch` prints the count).

### Oracles

| oracle | signature | where |
|---|---|---|
| panic in any step (hook records message + `file:line`) | `panic-<file>-<line>` | `failure.rs` |
| worker process died (stack overflow, abort): its seed re-runs with every op logged first | `abort-<status>` | `orchestrate.rs` |
| a step's **user-mode CPU** time over `--slow-ms` (5× for timer-only steps) | `slow-<op kind>` | `runner.rs`, `cputime.rs` |
| non-finite transform; negative item amount; an item uid in two places (inventories, loot, corpses, world items, nested contents); duplicate / stale / unindexed net ids | `invariant-…` | `oracle.rs` |
| > 50 000 entities over the warm world; dynamic colliders outgrowing entities by 1000; > 64 MB out in one step; > 200 000 datagrams in one RakNet poll | `growth-…` | `oracle.rs`, `runner.rs` |
| the probe (a valid standing tick) kicked, when the junk itself did not get the client kicked | `kick-<reason>` | `runner.rs` |
| every Sim ends with `SaveLoad`: our `.sav` writer, read back, a fresh Sim restored from it, invariants on that | `invariant-after-load-…`, `invariant-save-unreadable` | `runner.rs` |

Wall time is useless on this machine (other sessions' builds; page faults read as kernel time
that made a 30 ms step look like 1.5 s), hence user CPU time; a slow step must also repeat on two
replays (`worker.rs`), else it counts as `slow steps dismissed`.

Kicks the junk earned are expected — vanilla kicks too (`ServerMgr.OnNetworkMessage`: decode
failures are "Invalid Packet: <type>", unknown types "Sent Unhandled Message"; an exception in an
RPC handler is "RPC Error in <name>"; tick NaNs fail the proto's `ValidateFiniteValue`) — and are
only listed in the report's census.

## RakNet mode (`raknet/`)

`rsf_raknet::Server` (sans-IO) on a virtual clock with two real `Client`s: one honest, one whose
datagrams are dropped/corrupted at 5–80%, plus crafted datagrams from it and from spoofed ports:
ACK/NACK storms (up to 65 535 records spanning the 24-bit space), frames with edge reliable /
order / sequence indices, order channels past 32, split headers (count 0 … u32::MAX, index past
count), split floods (dozens of 8192-part ids), odd offline handshakes, garbage. Every server
call (datagram, poll, timeout) is recorded, so a case replays on a fresh server alone. Oracles:
panic, slow call, poll flood, and the honest client's last message must arrive. Minimized by ddmin
over the call list.

## Output

`out/fuzz/<sig>/`: `case.json` (minimized: ddmin over the ops, then halved floods and waits,
60 s budget), `case-full.json`, `failure.txt` (detail, seed, repro command). `report.md` groups
the run by signature with counts, plus the junk-kick census and how many joins ended awake.
`data/fuzz-allow.toml` lists signatures that are vanilla behaviour (one-line reason each; panics
and aborts cannot be allowed). Vanilla's own unchecked inputs are kept out of the generator
instead where they would mask a real bug: admin `inventory.give` with a negative amount sets a
negative stack in vanilla too (`ConVar.Inventory.give`), so the generator strips the sign.

## Found and fixed

| signature | cause | fix | regression |
|---|---|---|---|
| `panic-entity-visibility-rs-116` | an admin (AntiHack ignores admins) ticked to y = 1e30; the dungeon layer index overflowed | saturating; the top dungeon layer (vanilla's `FloorToInt` wraps and its lookup throws) | `tests/fuzz.rs`, `tests/visibility.rs` |
| `invariant-non-finite-transform-baseplayer` | `teleportpos` parsed with Rust's float parser: "NaN" | port of `StringExtensions.ToVector3` / `ToFloat` (through `decimal.TryParse`: no NaN, infinity or exponent; malformed is the origin, as vanilla teleports there) | `tests/fuzz.rs`, `console_args.rs` |
| `panic-world-dynamic-rs-179` | a dynamic collider at 1e30 put the dynamic grid's ray walk at the edge of i32 cell space | saturating cell steps | `rsf-physics` `world/tests.rs` |

## Not covered yet

- RPCs we do not implement are ignored, where vanilla's handler would throw on malformed args
  and kick "RPC Error in <name>" (surface.json has the read sequences to check them by).
- `maxpacketspersecond_*` flood kicks (`dispatch.rs` TODO): floods are processed, not kicked.
- No process-memory oracle: growth is entity, collider and output counts.
