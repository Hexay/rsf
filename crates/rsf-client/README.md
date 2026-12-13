# rsf-client

Headless client: handshake, entity cache, scripted movement and actions. Running it, the join sequence
and the bot harness: docs/client/HEADLESS-CLIENT.md. This file: how server traffic becomes state.

## State model

Three layers, each fed every server packet in arrival order (`dispatch::handle`):

| Layer | Holds | Source |
|---|---|---|
| `world::EntityCache` | Entities by net id: prefab, group, pose, flags, parent, the last full snapshot | `Entities`, `EntityPosition`, `EntityFlags`, `EntityDestroy`, `Group*` |
| `msg::Session` | Everything else the server says: RPCs, effects, console commands, replicated convars | below |
| `state::PlayerState` | Own inventory and open loot, as the action helpers read it | own snapshot, `UpdatedItemContainer`, loot RPCs |

`msg::Session` (`Client::session()`, or `Session::apply(&cache, &packet)` on a packet tap) has two halves:

- **Event stream**: every message becomes one `msg::Event` in an `Envelope { entity, event }`, drained with
  `Client::drain_events()`. One-shot things live only here: a hit marker, a toast, a door knock, a chat line.
  The queue is bounded (`EVENT_CAP`); `stats.events_dropped` counts what a consumer that stopped draining lost.
- **Stores**: the latest value of what a message replaces wholesale, so a consumer that joins late or
  samples per frame does not replay events.
  - `own: Own`, from RPCs only the owner gets: `loading`, `vitals` (metabolism with deltas applied), `modifiers`,
    `dead`, `respawn` options, `team` and pending invite, `markers`, the `crafting` queue, `active_workbench`,
    blueprints unlocked this session.
  - `stores: Stores`, one `Store<T>` (net id → value) per component: `model_state`, `containers` (another
    player's belt and wear), `aim_dir`, `montage`, `ai_state`, `vehicle`, `world_item`. An entry goes when the
    cache drops its entity (destroy, group leave).
  - `convars`: `ConsoleReplicatedVars`.

A store is added when two consumers would otherwise fold the same event; anything else stays an event.

## Decoders

`msg::decode(&RpcMessage)` looks the name id up in the census (`msg::census`, the server's whole
client-bound RPC surface: docs/client/MESSAGES.md):

1. **Typed**: a row of a family table (`msg/{player,item,combat,entity,vehicle,social,ui}.rs`),
   `rpc!("Name", "Type.Writer", |r| Event { … })`. The reader must end exactly at the last byte. `Type.Writer`
   is a server method that sends the RPC, checked against the census (tests/msg_registry.rs); it is data, not
   a `/// port:` tag, because the client reads what that method writes and does not port it.
2. **Layout**: any other census name is read by its census layout into `Event::Rpc { name, args }`, as strictly.
3. A name the build does not send (a plugin's) is counted in `stats.unknown` and skipped.

Console commands the server runs on the client (`msg::console`): item notes, the crafting queue, chat and
toasts are typed `ConsoleEvent`s; the rest are split into name and arguments.

Adding a decoder: take the top row of `task client:queue` lane M, read the layout from MESSAGES.md and the
field meanings from the writer, add the row and its event variant, run `tools/client-gate.sh --only msg`.

## Sending

`msg::send`: `Call` (server-bound RPCs) and `Command` (console commands), sent with `Client::call` and
`Client::command`. Builders are checked byte for byte against what real clients sent (tests/msg_send.rs).
