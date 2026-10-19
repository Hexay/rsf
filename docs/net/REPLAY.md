# replay — a real client's vanilla session, re-sent to rsf-server

`tools/replay` takes a vanilla tap capture of a real `RustClient.exe` session (docs/corpus/CORPUS.md),
boots rsf-server in-process on loopback with the same map and save, re-sends the client's packets
on the original timeline and diffs our responses against vanilla's, per client action. The
oracle is vanilla's own reply to the exact same input; the first divergence is the bug.

```
task replay -- --life all                       # out/replay/gather/{report.txt,report.json}
cargo run -p replay -- <vanilla tap.jsonl> [--out DIR] [--life N|all] [--until SECONDS]
    [--session first|last|#N|<conn>] [--map F] [--save F] [--truth DIR] [--colliders F|none]
    [--allow data/replay-allow.toml] [--pins false] [--server "+k v …"]
```

Exit 0 when no life diverges (allow-listed differences aside), 1 otherwise, 2 on bad input. Per
life it writes `life<N>-ours.jsonl` (our server's `+rsf.capture`), `life<N>-server.log` (every
`rsf_server` line at debug, unix times) and `life<N>-pins.json`.

## How it works

- **Session** (`plan.rs`): capdiff's session cut (`capdiff::session`, RustRelay-fake attribution).
  A *life* runs from a FinishLoading to the player's first wounded/dead snapshot, the next spawn,
  or the disconnect. Its spawn is RespawnAt's snapshot (position) and EnterGame's
  ForceViewAnglesTo (yaw). Each life replays against a fresh server.
- **Spawn alignment**: ticks carry absolute positions, so the server starts with
  `+rsf.spawnpoint x,y,z,yaw` (every spawn exactly there; docs/server/SERVER.md).
- **Handshake** (`drive.rs`): a raw rsf-raknet connection (`rsf_client::conn`) answers
  RequestUserInformation with vanilla's own GiveUserInformation (same SteamID; the server runs
  DevAuth) and Approved with vanilla's Ready. The join RPCs between Ready and the first
  FinishLoading follow at their offsets from our Ready.
- **Timing**: a life's client packets go out at `our FinishLoading + (t − vanilla FinishLoading)`,
  ticks included; responses are collected for 3 s after the last one.
- **Id remapping** (`remap.rs`, `view.rs`, `rewrite.rs`): both sides' server packets build a view
  (entities with prefab and position, the own player, its containers and items). Saved world
  entities keep their uid (the .sav); the own player, containers, items and held entities map by
  role (container, slot, itemid); other runtime entities (hotspots, markers, dropped items) by
  prefab and nearest position (≤ 2 m). Rewritten: the RPC target, PlayerAttack/OnProjectileAttack
  `hitID`/parents, MoveItem item + container, ItemCmd item, the tick's `activeItem`/`parentID`.
  Ticks are decoded against vanilla's delta stream and re-encoded against ours. Ids nothing
  matches (collectibles our populations placed elsewhere) are sent unchanged and reported.
- **Pins** (`pins.rs`, server `+rsf.pins`): vanilla places each next ore hotspot and tree X marker
  with `UnityEngine.Random`, and the real client aims at vanilla's spot. The replay hands the
  server vanilla's spots per owner in spawn order; the server uses them where vanilla rolls dice
  and only compares where the spot is computed (the first, ray-cast hotspot). `--pins false`
  replays without.
- **Diff** (`events.rs`, `align.rs`): each non-tick client packet is an action; its window runs
  to the next action or 1.5 s. Keys per side: RPCs (minus per-frame noise), `note.inv` toasts,
  effects, spawns within 12 m, updates of the action's target, destroys — with roles (own, held,
  target, other). Responses landing in the neighbouring window cancel out. Over the tick stream,
  own ForcePosition* RPCs on each side, matched within 1 s. The first divergence (action or
  correction) comes with our server's log lines from that window; enforced-check rejections log
  at debug under target `rsf_server::validate` (melee, AntiHack movement/kicks, pickups, effects).
- **Allow-list** `data/replay-allow.toml`: differences accepted per key (and optionally per
  action), each with a one-line reason; actions whose target is unmapped are shown (`~`), not
  counted.
