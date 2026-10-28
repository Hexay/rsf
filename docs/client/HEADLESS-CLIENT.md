# rsf-client: headless client (M1 step 1)

`crates/rsf-client`: a library plus the `rsf-client` binary. It joins a Rust server, keeps an entity
cache and drives a player with `Tick`s. Decisions: docs/design/M1.md. Wire spec:
research/08-protocol-handshake.md.

```
cargo run -p rsf-client -- join 127.0.0.1:28945 --walk 5 [--idle 2] [--auth steam|dev] [--no-world] [-v]
cargo run -p rsf-client -- join … --gather --map <.map> --start x,0,z --tree <netid> --ore <netid> \
    [--swings 4] [--hemp-wait 90]
```

`--gather` (`gather.rs`, needs auth level ≥ 1 for `teleportpos`): teleport to `--start`, pick
up the nearest hemp, swing the rock at the tree and the ore (approach by teleport, aim at the
bounds centre), log every `note.inv` and print them in the report. Script used for the W5
vanilla-vs-ours run (docs/server/GATHER.md).

`--cmd LINE` (repeatable): after waking, send each client console command, one second apart.
`--auth dev --userid N` joins vanilla only with the tap's `rsf.loopbackauth` on (docs/net/TAP.md).

## Policy: loopback only

`target::check_target` runs inside `Connection::open`, and `resolve_target` (CLI) requires every
resolved address to be loopback. So the library refuses a non-local server, not only the CLI. There
is deliberately no override flag (M1.md, "Client vs vanilla"). It makes one connection per process.

## Layout (shaped after azalea; plain structs, no ECS yet)

| Module | Role |
|---|---|
| `auth/` | `Auth` trait (`begin` → `Credentials`, `pump`, `end`). `SteamAuth` uses the session ticket from the running Steam client as app 252490 (feature `steam`, on by default). `DevAuth` uses a 32-byte zero token for our own server. |
| `target.rs` | loopback policy |
| `conn.rs` | rsf-raknet `ClientHandle` on `Profile::RUST`; one game packet per RakNet message |
| `join.rs` | pure handshake state machine: `AwaitingRequest → Authenticating → [Queued] → [LoadingWorld] → Spawning → InGame` |
| `world.rs` | `EntityCache`: Entities (full replace), EntityPosition/Flags/Destroy, GroupEnter/Leave/Destroy/Change; finds our own player by `basePlayer.userid` |
| `rpc.rs` | the server RPCs we act on (StringPool ids from out/truth/25675327/stringpool.json) |
| `movement.rs` | `Mover`: builds `PlayerTick`s and delta-encodes them with `rsf_net::TickStream` |
| `client.rs` / `dispatch.rs` | `Client::{join, wake, walk, idle, disconnect}` and per-packet dispatch |
| `action.rs` | `Action` + `Client::act`: hold, attack/swing (FIRE_PRIMARY and the PlayerAttack ride the next tick), pickup, loot, move, drop, console |
| `attack.rs` | `MeleeHit` → `PlayerAttack`; local hit point/normal = target's `InverseTransformPoint/Direction` from its cached pose (no scale) |
| `state.rs` | `PlayerState { inventory, loot }`: one packet reducer for the client and rsf-game's packet tap (UpdatedItemContainer, UpdateLoot, RPC_OpenLootPanel) |

Steam: `steam_api64.dll` is delay-loaded (`build.rs`), so the `dev` path needs no DLL, and a
missing DLL gives an error message instead of a loader crash. `cargo run` puts steamworks-sys's copy
on PATH. To run the exe directly, copy the DLL next to it. If Steam is not running, not logged in,
or offline, `SteamAuth::init` reports that.

## What the client sends, and why

- **GiveUserInformation**: magic 228, the SteamID, protocol 2634, `windows`, the persona name,
  branch `""`, the 240-byte ticket, empty EOS id and token, changeset and build time, and `en`.
  **Gotcha:** an online server applies the live Facepunch manifest's `ClientVersions` minimum
  (ConnectionAuth.cs:122-130). Our first attempt with changeset 0 was rejected with "Client update
  required. Apply "Rust - Staging Branch" update". The defaults are now `i32::MAX` (the check is
  `>=`).
- **World**: we send `World(1)` when `Approval.levelTransfer` is set, then wait for status Done.
  After 20 s we send Ready anyway.
- **Ready**: `ClientReady { clientInfo: [client.headless=rsf-client], globalNetworking: true }`.
- **Tick**: 20 Hz, sent RELIABLE_ORDERED, because the delta chain cannot survive loss [inferred:
  the client's send method is not in the server build]. The first tick is encoded against a
  NaN-poisoned baseline, so position, eyePos and deltaMs are always written. This is the
  reused-sleeper baseline gotcha from report 08 §5. Every tick sets `OnGround`, aim
  (0, yaw, 0), `eyePos = pos + 1.5 y` (PlayerEyes.EyeOffset), and FORWARD while walking.
- **Wake**: a fresh or reused player spawns asleep. A just-pressed JUMP runs `EndSleeping`
  (BasePlayer.cs:15288).
- **Walk**: 2.5 m/s in a straight line. There is no terrain model, so height is held constant. When
  the server snaps us back (RPC `ForcePositionTo*`), the walker turns 90° and continues, up to 4
  headings, until it is `metres` from the start.
- **Disconnect**: `DisconnectReason("Disconnected")`, sent ReliableUnordered + Immediate, then the
  RakNet close. This mirrors Facepunch.Raknet `Client.Disconnect`.

## Verified against vanilla (2026-10-17, staging 25675327, seed 1, size 1000, encryption 0)

The server was started by `tools/tap-run.ps1 -CaptureSeconds 1500 -StopFile <flag>`, with the
RustRelay fake spectator on, using the user's Steam account. The server log shows:

```
127.0.0.1:50225/76561199362959075/yaxe Rejecting connection - Client update required. ...   (changeset 0)
yaxe with steamid 76561199362959075 joined from ip 127.0.0.1:50400 with platform windows
	NetworkId 76561199362959075 is 4705 (yaxe)
yaxe[76561199362959075] has spawned
127.0.0.1:50400/76561199362959075/yaxe disconnecting: Disconnected
```

These are the lines from the run that spawned the player. The final session reconnected to the
sleeper, and the client log shows:

- Approved at +1.3 s (Steam auth included): `level="Procedural Map" seed=1 size=1000 encryption=0
  transfer=true version="main#166613"`.
- The World transfer took 4 packets (361 prefabs, 2 paths) before Done.
- After Ready: 794 GroupEnter, 693 entities, StartLoading, ConsoleReplicatedVars (249), and
  FinishLoading 1.5 s after connect.
- The client woke on the first JUMP and walked 5.0 m with one turn. Heading 0 was blocked after
  about 0.1 m; heading 90 was clear.
- The server's own snapshot of us moved from x = 75.017 to 80.017.
- The RustRelay spectator's `EntityPosition` stream for entity 4705 ends at (80.017, 1.248, -82.198).
  That is independent proof that the server accepted the movement.

The first session walked at heading 0 (inland). The server accepted about 1.1 m, then forced us back
on every tick. No antihack line is logged at the default `antihack.debuglevel`, so the exact check
is unconfirmed [inferred: rising terrain → noclip/terrain check].

### capcheck on the capture (72093 packets: 3 client sessions + spectator)

| dir | type | total | exact |
|---|---|---|---|
| in | GiveUserInformation | 3 | 3 |
| in | World (request) | 2 | 2 |
| in | Ready | 2 | 2 |
| in | Tick | 167 | 167 |
| in | DisconnectReason | 2 | 2 |
| out | RequestUserInformation / Approved / World / ConsoleReplicatedVars / DisconnectReason | 3 / 2 / 8 / 4 / 1 | all |
| out | Entities | 22797 | 22797 (31 before the fix below) |
| out | EntityPosition / GroupEnter / GroupChange / RPCMessage / EntityFlags / PackedSyncVar / Effect / EntityDestroy / GroupLeave / GroupDestroy | 46358 / 1590 / 423 / 331 / 197 / 189 / 7 / 5 / 1 / 1 | all |

**Codec bug found and fixed.** The game's `ItemOwnershipAmount.Serialize` writes in declaration
order (username 3, reason 1, amount 2), not in field-number order. `DemoShot` likewise writes field
8 last. protoschema sorted fields by number and lost this. It now records `emit`, the write
position, asserts that Serialize and SerializeDelta use the same order, and sets `emit` only when
the order is non-ascending. protogen then encodes in `emit` order. In schema 25675327 only those two
messages changed. The regression test is
`rsf-proto` `writes_follow_the_game_serializer_order_not_field_numbers`, using the captured bytes.

The join sequence on the wire (tap, final session):

```
out RequestUserInformation → in GiveUserInformation → (+1.3 s) out Approved → in World → out World ×4
→ in Ready → out GroupEnter ×230, Entities ×2, RPC ×5, ConsoleReplicatedVars, GroupEnter ×564,
Entities ×693, RPC ×4 → in Tick … (Entities updates of us interleaved) → in DisconnectReason
```

## Not verified / open

- Encryption 1 (XOR) and 2 (EAC) are rejected with a clear error. Only encryption 0 is supported.
- There is no terrain height: walking up a slope or off a ledge depends on the turn-on-correction
  fallback. A `.map` heightmap query (rsf-world) would replace it.
- Not exercised: QueueUpdate (the server was empty), death or respawn (`RequestRespawnInformation`),
  the client keep-alive RPC (ticks already refresh `lastTickTime`), and C→S RPC/ConsoleCommand
  traffic.
- Real-client choices are guesses: Tick reliability, `ClientReady.clientInfo` keys, and the
  World-before-Ready order.
