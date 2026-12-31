# Probes — function-level records from vanilla and from ours

A probe records one call of a named function: its inputs, chosen state, and result. Vanilla's come
from the tap mod (Harmony, `tools/tap/src/Probe*.cs`); ours from rsf-server at the matching
`/// port: Type.Method` function. The replay aligns the two streams per action and reports the
first function whose record differs. Config keys (`data/probes.toml` hand-written,
`data/probes.auto.toml` generated), `stack`, size limits: docs/net/PROBES-CONFIG.md.
`+rsf.probes <toml>` (ours) / `RSF_PROBES=<file>` (tap mod; `botfarm --probes`, `repro up --probes`)
enable them; no config = off, zero cost. Botfarm and `repro run` pass the same file to the replay.

## When

`when` keys, all optional, all must hold; a call turned down writes nothing, takes no `seq` and
none of the cap. `ent`/`user`: lists of net ids / SteamIDs (each side its own net ids); `prefab`:
substring of `this`'s lowercase prefab path; `frames = "a-b"`: det frames (vanilla
`Time.frameCount − DetClock.StartFrame`, ours `SimTime::frame − StartFrame`; without det mode the
raw frame); `t = "a-b"`: the record's `t`; `args = { name = value }`: a recorded param or watch path
equals the value as the record writes it (floats as `"0x…"` bits, vectors as arrays). A key the
call cannot tell (ours' `#[hit]` traces have no `ent`/prefab) fails. Code: `tools/tap/src/ProbeWhen.cs`,
`crates/rsf-server/src/probe/when.rs`.

## Call chains

`within = "Type.Method"` records a fn only while a call of that fn is in flight (vanilla: it must
be probed too; ours: a `#[hit]`/`#[port]` tag on the caller chain). `changes = true` (vanilla,
leaf `ret` probes) writes a call only when its `ret` differs from that entity's last written one; every
`rsf.mark` forgets them, so a window's slice opens with each entity's value and a missing record means
"unchanged" (`seq` skips the dropped calls). `callees = N` / `callers = N`
arm every fn `rsre xref` names to depth N, each as its own probe: `ret`, the root's `cap` (else
40) and `stack`, a callee `within` the root, and only `frames`/`t` of its `when`; engine types (`UnityEngine.`,
`System.`, `Unity.`, `Facepunch.`), accessors, operators, ctors and generics are skipped. botfarm and
`repro up --probes` expand on their own (cached in `out/botfarm/probes-expanded/`) and hand both
sides the expanded file; for ours alone, `botfarm probes-expand IN [--out F]`. An unexpanded file is an error on both sides.

## Trace (`+rsf.trace <toml>`, ours)

Same format; arms every `#[hit]`/`#[port]` fn it names (by `fn` or `tags`): params that convert
(as `#[port]`'s, `loose`), `Entity`/`Option<Entity>` params by name as net ids (`"e<idx>v<gen>"`
when the entity has none by the step's end, e.g. killed in it), `ent` = `#[port]`'s `this` else
the first `Entity` param, `ret` always (an `Entity` result as a net id), and `pt` = the pins' clock
(`populate::pinned::clock`, null outside replays). Records are written at the step's end (entity
resolution, `trace::flush`). Into `trace.jsonl` beside probe.jsonl. Separate from
`+rsf.probes`, so regress's probes≠ never moves. Off, a `#[hit]` call costs one relaxed load of
its static; armed, only the named fns build records. The log line lists configured fns with no
`#[hit]`/`#[port]`. Through the replay: `--server "+rsf.trace F"`. `probe/trace.rs`.
Also `f` (step), `vt` (vanilla's `Time.time` bits, null outside replays), and `trace.fns.json` (the
armed fns) beside it, for `replay calldiff` (docs/net/replay/CALLDIFF.md).
A fn whose line is a possessive (`/// port: T.M's …`) is a part of `T.M`: directly inside `T.M`'s record it records
nothing. Tag every helper of a ported method that way (an overload is `T.M(Type)`), else it counts as a call of `T.M`.
- Nested types: tags keep `+` (`Rust.Ai.Gen2.CritterAnimalFSM+Trans_NoPlayerConnectionsInRange.
  EvaluateInternal`).
- `t` = ours' epoch (`+rsf.epoch`, replays 1800000000) + sim time; records of the boot frame all
  read exactly the epoch, later ones advance. `frame` is not recorded.

## Reading records (`replay probes`)

```
replay probes <probe.jsonl | trace.jsonl | dir> [--trace] [--fn S,…] [--ent N,…] [--user N]
    [--field P,…] [--t a-b] [--max N] [--bits]
```
One line per record in file order: `L<line> t= seq= fn ent= user= pt= d=<depth> k=v … stack=[…]`,
hex-bit floats as numbers (`--bits` keeps the hex beside them). A dir means its probe.jsonl
(`--trace`: trace.jsonl). `--fn`/`--field` match substrings; `--t` is the record's `t` (either
end may be empty). `tools/replay/src/decode/`.

## Auto probes

`replay probes-gen` (defaults: `--ledger out/ledger/26139947.json --hand data/probes.toml
--exclude data/probes.exclude.txt --cap 40 --out data/probes.auto.toml`) writes the hand file
verbatim, then one `auto` probe (all simple params, `ret`) per resolved method of the ledger
(`task ledger -- <build>`). Skipped: accessors, operators, constructors, generics, Span/pointer
params (Harmony boxes `__args`), and the globs of `data/probes.exclude.txt` (per-frame/per-entity
fns, network plumbing, pure helpers, fns whose patching breaks a static constructor — each with
its reason). Regenerate after a ledger change. Gotcha: the tap patches at mod load; a new
`not patched: The type initializer for … threw` in the server log means a fn to exclude.

## Re-arming a running vanilla

`rsf.probes <probes.toml>` (tap console command, RCON-reachable, absolute path) unpatches only
the probe patches (other taps keep theirs) and patches the new config; no restart. probe.jsonl is
appended to after a `{"fn":"rsf.probes","v":{"file":…}}` record, `seq` keeps counting, so
botfarm's slice offsets hold. A config that fails to parse keeps the current probes. Works on a
vanilla booted without `RSF_PROBES` too (NavTap's `RSF_TAP_NAV` stays load-only).
`callees`/`callers` need expanding first: `botfarm repro run <script> --probes F` does it, sends
the command, and keeps F for ours' replay and later runs. `ProbeArm.cs`.

## Caps

A capped fn records at most `cap` calls per wall second on vanilla; the first call over writes
`{"t","seq","fn","capped":true}` and the rest of that second records nothing. The replay drops the
fn from every action window that overlaps a capped second, on both sides, so occurrence pairing
holds. `probe-done.json` (beside `probe.jsonl`): `records`, `capped` (calls skipped), `ms` in the tap.
Det runs (`RSF_DETERMINISM`, not passive) count det-clock seconds instead (32 frames at the default
step) and the whole boot before det frame 0 as one second, so identical runs keep identical records
whatever the machine speed. A det capture's `capped` marker `t` is still wall time.
`max = N` (opt-in) caps a fn's records per arm (boot or `rsf.probes`): past it calls record nothing and
count as `maxed` in probe-done.json; a vector probe's skipped call (over `max` or `cap`) writes its `skip`
line only when a record was written while it ran (tools/tap/src/ProbeTap.cs `OverBudget`).
Right under a vector probe's full record such a call is written anyway as `"light":true`: args, `ret`, `out` and `post.rng`, no `pre`
or nodes, so the caller's calls are whole and the callee gets no vector from it. At most 256 per full record, then skip lines.
A call the tap fails to record (an arg or snapshot that throws) becomes a skip line with `"failed":true`: the game's
method still runs, its callees stay under it, its caller's vector is `partial`. `failed` in probe-done.json counts them,
server.log has each fn's first stack (`probe record failed`). `task tap:test`. Before 2026-12-13 such a call skipped
the game's method, threw into its caller and left every later `depth` one too high.
The tap's own calls to probed getters while it records leave no line and count towards nothing (`_busy`); captures
before 2026-12-13 hold them as callees of the recorded fn, so its vectors may be `partial` for no other reason.
Two det runs record the same multiset (order within a frame may differ). Cost: every auto probe
armed ≈0.3 % of wall time, ~9 µs per record. Gotcha: a fresh electricity capture fails rsf-io checks the
checked-in vectors pass (callees carry `rng`; det mode's `GetFrameBudgetForQueue` is unlimited).

## Record: one JSON object per line, `probe.jsonl` (beside `tap.jsonl` / in the replay `--out`)

```json
{"t":1793716676.079,"seq":17,"fn":"Planner.HasLineOfSight","depth":0,"ent":24855,"user":76561190000000000,
 "v":{"deployPos":[1,2,3],"player.eyes.position":[1,2,3],"ret":false}}
```

- `t`: unix seconds at entry (vanilla wall clock, same clock as `tap.jsonl`); ours: the replay's mapped time.
- `seq`: per-stream call counter, taken at entry; `depth`: nesting of probed calls (a probed fn
  inside another; outermost 0). A record is written at exit, so nested records precede their parent's.
- `ent`: net id of `this` when it is a networkable, else null; `user`: SteamID of the first
  BasePlayer-typed param, else of `this` when it is a player, else null. Ours adds `"loose":true`
  when the call site could not tell them.
- Timing: `args` and `watch` are read **before** the call, `ret` after it (absent for void fns or
  `ret = false`; null when the fn threw). Main thread only.
- Names: a path's first segment is a param name or `this` (`this.aimDir`); the rest are fields or
  properties. All overloads of `fn` are probed; a name an overload lacks is unrecorded.
  `args = []` records no params. By default a vector probe records every param but `out` ones, another probe those with a form.
- `out` (2026-12-13, vector probes): `{"<param>": value}` of every `out` and `ref` param after the call, in `args`' forms; absent
  when the call threw. `args` holds a `ref`'s entry value (tools/tap/src/ProbeOut.cs).
  A recording without them: its callees that have such params carry `out_lost` (`Call::out_lost`), never an answer for a port that needs them.
- `names` (2026-12-22, in a vector's `pre`): `PlayerNameID` messages in the pool at entry, whose strings a save reuses
  (`entity::msg_pool`). A `Stream` param or return is base64: a param's `args` value is what it held, its `out` what the call left.
- `map` (2026-12-13, a vector probe's full records; `Vector::map`): `{"size","seed","level"}` of the world vanilla ran on.
- `enc` (2026-12-13): the value encoding (`ProbeValue.Encoding`), also in probe-done.json and, as `Vector::enc`, on a
  vector. From 3 on `null` means null (a path: some link is null or an index is past the end), and what the tap can't
  record is `{"$unrecorded": "<type>"}`, with `"why"` unless the type just has no form: a member the type lacks, a getter
  that throws, an entity without a net id (killed, or a prefab). A `state` path whose first member
  a node's type lacks is left out, except on the first node. probe-done.json `unrecorded` counts them per type.
  No `enc`: all of those were `null`, and a `save` probe's snapshot cleared `BasePlayer._playerStateDirty`.
- `v`: name → value. Values: bool, int, string, f32 → **its bits as a u32 hex string `"0x3f800000"`**
  (bit-exact, no decimal round-trip), Vector3/Quaternion → array of those, entity → net id, null.
  Since `enc` 3 (tools/tap/src/ProbeForms.cs): `EntityRef`, `EntityRef<T>`, `IORef` → net id (0 unset; a dead entity's
  last id); `Networkable` → its ID; `Connection` → userid; `Item` → uid; `ItemContainer` → `{"uid","capacity",
  "flags","items"}`, an item `{"uid","info","amount","position","_condition","_maxCondition","flags","skin","contents"}`;
  `WeatherPreset` → `{"preset"}`, its index in `Climate.WeatherPresets`, or -1 and its numbers (`Wind`, `Clouds.Size`, …);
  `ItemDefinition` → itemid (a vector probe's item args: § Vectors, Items); `Rigidbody` → `{"linearVelocity","angularVelocity","position","rotation","sleeping","isKinematic"}`;
  `EncryptedValue<T>` and any one-field struct → what it holds; `GameObjectRef` → resource path (`""` unset); `Bounds`
  → `{"center","extents"}`; `DamageTypeList` → its floats; `Phrase` → `{"token","english"}`; a struct of simple fields
  → its fields by name; a `byte[]` over 256 long (a map layer) → `{"len","md5"}`. A `HitInfo` arg → an object of its public fields by vanilla
  name (`damageTypes` its 28 floats; tools/tap/src/ProbeHit.cs), decoded by rsf-server `vector/hit_arg.rs`.
  A `TrainTrackSpline` → `{"spline": <truth trains.json path>}` (tools/tap/src/SplineRef.cs).
  A `BaseNetworkable.SaveInfo` → `{"forDisk","forTransfer","forConnection": {"userid","player": <net id>} | null,
  "time": <cachedTime.Time bits>, "frame": <cachedTime.FrameCount>, "real": <its RealTimeSinceStartup bits, since 2026-12-22>}`; a vector probe adds `"msg"`
  (base64 `ProtoBuf.Entity` of `info.msg` at entry) and writes the record's top-level `"msg"`, its form
  after the call (tools/tap/src/ProbeSave.cs; captures after 2026-11-23, older ones record `{}`).
  A vector probe's `BaseNetworkable.LoadInfo` → `{"fromDisk","fromCopy","fromTransfer","msg"}`, `msg` the
  record being loaded (captures after 2026-11-24; older Load vectors have no arg and skip).
  A Dictionary keyed by entities → `[[<net id>, <value>], …]` in enumeration order (free slots
  not recorded); a Gen2 `SenseComponent.VisibilityStatus` → every instance field by name
  (`<clarity>k__BackingField`, `lastKnownPosition`, …). Both are
  tools/tap/src/ProbeSense.cs, rebuilt by rsf-server `animal/brain/vector_sense.rs`; captures before
  2026-11-23 keyed such a Dictionary by the entity's name.

## Ours

- `crates/rsf-server/src/probe/` (API and cost in its module doc). Ours writes `probe.jsonl`
  beside `+rsf.capture` (the replay's `--out`), else in the cwd, plus `probe.fns.json`: `fns` =
  the configured fns of every `#[port]` function (via `inventory`) and of rsf-io's `traced`
  (`rsf_io::trace::names`), `config` = every configured fn, `hit_only` = configured fns ours ports
  with `#[hit]` alone (reached, never recorded). `t` = the sim's epoch plus sim time. The replay
  prints `== probes: N of M config fns armed; unarmed: …` — a probes≠ of 0 means nothing for the
  unarmed ones.
- rsf-io's graph ports record through `probe::io_sink` (`Io::probe`, attached in `io::with_io`).
  A `traced` site that computes its name lists it in `rsf_io::trace::COMPUTED`. `this.<field>`
  watches read the node's modelled fields (`rsf_io::vector::fields::fields`, vanilla names;
  `Sink::enter_this`); a field the node doesn't model is null. `when.prefab` fails on them (no
  prefab on the node).
- Two more ways in. `probe::call(world, "Type.Method", |w| Site {..})` + `probe::ret` for full control
  (watch paths, ent/user from components). Or `#[crate::probe::port(..)]` on the `/// port:`
  function (proc macro `crates/rsf-port`): records every parameter that converts
  (`probe::ProbeArg`: numbers, bool, str, vectors, quats, Options of those) under its camelCase
  name, and the return value; the rest is skipped. It reaches the probes through a thread-local
  `Sim::step`/`Sim::console` set (`probe::scope`), so it needs no world parameter.
- Converting a function: add the attribute under its doc comment —
  `#[crate::probe::port(this = e)]` (`this` = vanilla's `this` entity → `ent`; `user` = it when a
  player), `player = p` for vanilla's first BasePlayer param, `world = cx.world` when the world
  is not `world`, `ent = None` / `user = None` for a static or non-networkable `this`. Without
  both ent and user the record is loose. Not for `const`/`async` fns; a fn returning a
  reference or `impl` records no `ret`. Don't put it on a fn that also calls `probe::call` for
  the same name. Converted so far: `rg 'probe::port' crates/rsf-server`.

## Comparing

Records pair by (`fn`, `user`, `ent`, occurrence order within the replay action's window); a fn
ours ever records `loose` pairs by (`fn`, occurrence) on both sides. Only fields both sides
recorded compare (ours may name a parameter differently or not convert it). Vanilla records of
fns ours cannot make — neither in its `probe.fns.json` nor in its records (hand-written sites
are not registered) — count as `unprobed` and are not paired. An action's first
differing call is the earliest (vanilla `seq`) of: an unequal pair, a call only vanilla made; else
a call only ours made of a fn vanilla recorded somewhere — the member's own calls (`user`) before
calls of no or another player (a gun ticking in every window would otherwise name every action).
A no-player record ours put one window off vanilla's, within 0.15 s of the boundary (ours'
dispatch offset), moves over first: `tools/replay/src/probe_carry.rs`.

- replay: vanilla's `probe.jsonl` beside the capture turns probes on (`--probes <toml>`, default
  `data/probes.toml`; `none` = off). Report: a `== probes` totals line and, per action, its first
  differing call; report.json `probes`. Code: `tools/replay/src/probes.rs`, `probe_report.rs`.
- Window: a record goes to the latest-starting action window holding its `t` of the member whose
  `user` it is; `user` null → any member's. Records in no window count as "outside".
- Unseen: vanilla records on an animal or corpse its pinned bites/eats name but neither the save
  nor any pin holds (fights no client saw; ours skips them: docs/server/ANIMALS.md § Pins) stay
  in the comparison, unpaired and counted (`multi_pins::unseen`); an action whose first differing
  call is one gets cause `unseen animal fight (<fn>)`, not `probe <fn>`.
- `ent` and entity-valued numbers compare through the replay's id remap (vanilla's id → ours):
  the slot member's, else any member's (`probe_report::ours_id`); an entity no message named (a
  gun ticking, a shell) is matched by prefab and position as it leaves a view or at the end
  (`Remap::settle`, reports only, never used to rewrite);
  `user` is not remapped (dev auth keeps the SteamIDs).

## Triage

Multi-session replays (botfarm, `repro run`) group differing actions by cause = `probe <fn>` (the
action's first differing call) else `message <kind>` (`causes::key`): report.txt `== triage`,
report.json `triage: [{cause, fn, count, examples, where, repro}]` (`tools/replay/src/triage.rs`).
`where` = the fn's `/// port:` locations from `out/ledger/26139947.json`; `repro` = this replay's
command with `--until` just past the earliest example and `--out <out>/repro` (offline, no vanilla).

`botfarm triage <run>` merges a run's scenarios into `out/botfarm/<run>/triage.md`, ranked by
count, with the scenarios per cause, an example and its repro. Reports from before the triage
section fall back to their message-kind causes and a repro rebuilt from the scenario.

## Vectors (trace oracle)

A vector probe records the state a vanilla fn reads and writes, so a port is checked against it
offline in milliseconds (no vanilla, no replay, no gate).

- Probe keys (`data/vector-probes/<system>.toml`, beside the usual `fn`/`cap`): `state` = node
  fields (`@Base` = every encodable instance field from the runtime type up to `Base`; paths take
  `*` over a collection), `graph` = edge paths (entity, net id or lists of those) walked BFS from
  `this` and entity args, ≤ 64 nodes; a static fn starts at the entities its `statics` hold;
  `statics` = static fields/convars (`Type.field.path`), `clock` (Time.time, realtime, frameCount),
  `rng` (UnityEngine.Random state), `invokes` (pending Invoke names per node), `roots` (statics
  whose entities join the walk's start, e.g. `RFManager._listeners`), `sphere` = `["<Type>", "<radius member>"]`
  (the entities of that type in the grid cells `Query.Server.GetInSphere` walks round `this` join the start; `s`
  lists them in the grid's order as `Query.Server[Type]`, `out` the `List` params the fn fills; `["grid", "<static SparseGrid>"]` = its `GetNeighboors` round `this`,
  a third item `"<n>"` = `GetInBounds` of the fn's `Bounds` param expanded by n; `s` key = the static's path), `overrides` (also patch
  every subclass override, recorded as `Sub.Method`), `like` (copy those keys from a probe),
  `save` (each networkable node carries `save` = base64 `ProtoBuf.Entity` of `Save(forDisk)` +
  `PostSave`, `tools/tap/src/EntitySave.cs`, and `save_rt`, the RealTimeSinceStartup it ran at; a node the call killed: `"destroyed":true`, no save,
  its entry net id (Kill drops `net`; captures before 2026-11-20 wrote `"id":null`: `replay vectors`
  fills it by position from a raw probe.jsonl, loading a stored vector pairs it by type and order or
  skips it, rule in crates/rsf-vectors/src/killed.rs); a save that throws (a probe before
  ServerInit: `LivestockAnimal.Save` reads `timers`, set in ServerInit) records
  `"save_error":"<exception type>"`, no save, so the bench spawns that node from `prefabID` or skips
  it; probes and RandTap record nothing while it saves). The generator lists saved fields in `state`
  too: a save restores a field only if its `Load` does and the node carried one (BallistaGun.aimDir:
  saved, yet missing from the r1 vectors' pre). Held classes (`treeAdditionPrefab`, a GameObjectRef) record the fields the fn reads,
  a base's included (rsre packet `Bases`). rsf-server's `data/vector-probes/server/<system>.toml` are generated:
  `replay probes-gen --vectors <system>`, its args in the header's `# args:` line; regenerate them
  all with `tools/probes-regen.sh` (an auto-property's `<X>k__BackingField`, read through
  `get_X`, counts as a field: rsre `MethodFacts.IsAutoBacking`).
- Args: an `RPCMessage` param records `{"player": <net id>, "read": "<base64 of the unread stream>"}`
  (read at entry, position untouched) and its player joins the graph roots. A `SaveInfo` param
  (§ Record) carries the entry msg, the record the msg after the call (`Vector::msg`), and its
  connection's player joins the roots. A Load port's `disk`/`msg` param is the LoadInfo's msg
  (`Vector::load_info`). `replay vectors` keeps disk and network saves, and saves that
  wrote the msg or not, as separate shapes. The bench decodes the SaveInfo (older vectors: a disk
  save), lends the viewer a connection (`Player.owner`, `SubscriberIndex`), starts a `&mut` msg param
  from the entry msg and compares it after the call leaf by leaf (`check::compare_msg`); a network
  save whose port reports no msg fails (`vector/save_arg.rs`). The viewer's own save is not compared
  (an input; its loadingTimeout moves with realtime between the snapshots). Network-save vectors:
  data/vectors/server/npc-networking-net (botfarm repro, bigmap herd).
- Record: the usual call record plus `pre` / `post` = `{nodes:[{id,type,v,save,inv}], s, clk, rng}`; post
  re-walks pre's nodes (a fn may cut the edges or empty the statics it started from). A call over
  `cap` writes `{"skip":true}` so nesting survives (the replay drops those). PROBES-CONFIG.md § Size limits.
- `pre.tdbl`: `Time.timeAsDouble` (`clk` holds only its float).
- `info` on a pre player node: its `Connection.info` (`global.god`), which `replay vectors` takes from the client's Ready in the
  tap.jsonl beside the probe.jsonl (crates/rsf-vectors/src/client_info.rs); the bench sets it on the lent connection.
- `around` on a vector (`replay vectors --around`): entities no node names, by their last network save in the same tap.jsonl
  before the call (crates/rsf-vectors/src/around.rs): held entities of the nodes' items, building blocks in the nodes'
  network groups. The bench builds them like nodes and never compares them. Other entities near (deployables, doors) stay out.
- `unrecorded` on a vector: callees the capture may have lost to inlining (PASSIVE-CAPTURE.md § Gotchas).
- Capture: `tools/vectors-run.sh` (`SYSTEM=electricity`, `task vectors:capture`, under the vanilla
  lock) runs `data/scenarios/<system>.txt` on a deterministic vanilla (research/determinism-spike.md)
  with the tap's scenario commands (`rsf.spawn <tag> <prefab> <x> <z> [yaw] [dy]`, `rsf.wire`,
  `rsf.call <tag> <Method> [args]`, `rsf.set`; lines `<frame> <command>`, `RSF_SCENARIO`), then
  `replay vectors <probe.jsonl> --out data/vectors --cap N --per-shape K` (crates/rsf-vectors)
  pairs calls with their direct probed callees, stores post as a diff against pre and keeps ≤ K
  vectors per outcome shape (this type, written fields, ret, callees), ≤ N per fn. The det boot
  loads `<save>.navmesh` when its `.key` matches (the first boot writes it); boot and frame costs:
  research/determinism-spike.md § Cost.
- Check: a crate implements `rsf_vectors::check::Port` (build state from `pre`, run the port, report
  nodes/statics/invokes/rng/ret and its traced direct calls); `check::run_dir` compares bit for bit:
  every field vanilla wrote, nothing it kept, same statics, invokes, RNG state, return and callee
  sequence (args + returns). `task vectors` = `crates/rsf-io/tests/vectors.rs` (must have 0 fails).
  A port skips what it can't model (class not ported — reached only when dispatched to —, physics,
  graph at the cap) and says why in the table. `Port::normalize_static` maps a vanilla static to
  what the port models (rsf-io: the powergrid inputs → `powerline_energy`).
- Tamper: `RSF_VECTORS_TAMPER=<fn substring>[,…]` (`.` = all) on any crate's vector test reruns each passing
  vector with one recorded output changed at a time and prints `TAMPER <fn> <dir>/<src> paired N: <what
  failed it>`, or `CANNOT FAIL` (`rsf_vectors::tamper`; rerun, so a port echoing `post` is caught). `kept …`
  or `rng` alone only shows that the call had no side effect. Before a loader stops skipping a kind of
  vector: tamper it, and inject each value the unrecorded state can take; every one must pass.
- rsf-server (research/port-harness-design.md): `crates/rsf-server/tests/vectors.rs` over
  `data/vectors/server/<system>/`; filter `RSF_VECTORS=<T.M>`, `RSF_VECTORS_SHUFFLE=<seed>` (order
  leak check). Pre nodes load from their `save` like a live server's save (`SpawnPins::live_save`,
  awake players), invokers come from `#[hit]`/`#[port]`, one per `/// port:` line (a later line's only
  for a tag no port carries: `vector::Alias`); a vector's method no tag spells as it does runs under
  its namespace-less, `+`-nested or accessor-less spelling (`vector/spelling.rs`). A `Load(LoadInfo)` override's
  fresh `this` is built from the record, whose `BaseEntity.Load` part ours does at spawn (`vector/loaded.rs`): its vector
  checks the whole loaded entity, but for the group (`Spawn`'s until every Load is done) and what a more derived
  override loads after the call, which start at pre's values. A call that gives `this` its net id (`InitLoad`) is
  compared on it, as the field `net.ID` (`rsf_vectors::born`). A node killed before the call is built alive if the fn
  never reads `IsDestroyed` and ours' call doesn't kill it, else the vector skips. `vector/hold.rs` puts back what the
  restore can't take from a save: a container without a uid yet, a ResearchTable's own save clock, a player's shelter count. Post is compared as
  save-proto leaves; `out` params and statics no save holds, as the invoker reports them (`vector/answers.rs`).
  A Save vector's recorded msg is compared with ours' whole save of `this` (`Observed::msg_chain`).
  A vector with a pre field ours doesn't model runs anyway. A pass stands. A fail is
  `fail-unmodelled` (`Outcome::FailUnmodelled`) only when vanilla's fn reads such a field (its rsre
  packet closure, `out/packets/26139947/<fn>.json`, by field name: `vector/reads.rs`); else, or with
  no packet, it is a real fail, its message ending `unread unsettable <field>`. A fail-unmodelled
  doesn't fail the test, and the status file's `fail_unmodelled` keeps the fn out of `porttags
  select --vectors`, as a fail does.
  A component `this` records its host's net id: the part type implements `probe::ProbeHost`, its
  lender sets `probe::host_scope` (`with_heli`, the bench); an instance method without a part param
  takes `#[hit(host = true)]`. The bench keeps the static colliders (each vector's entities drop
  theirs; a bench entity on a net id `pre` names is parked meanwhile: the bench boots the map, vanilla's
  capture the m2 save, so ids collide, `vector/park.rs`); a saved node without a group (taken mid-ServerInit) leaves the one its restore joined; a
  saved rider whose seat isn't a node sits on a stand-in with the seat's net id (`vector/seat.rs`); a racked gun, never
  a node, is built from its WeaponRack's save (`vector/racked.rs`); a
  player saved under a parent that is a node gets it back at the saved local pose (`vector/aboard.rs`); a
  pose key (`transform.rotation`) is set when ours models it with a setter, else the build answers it.
  Gen2 brains: a vector that records a brain component (SenseComponent, RustNavMeshAgent, NPCNetworking)
  or calls a `Rust.Ai.Gen2.` fn gets the bench's `Ai` (data/ai/prefabs, the m2 save's navmesh,
  `RSF_RUSTNATIVE`). Each pre animal of a covered class gets a brain as InitShared leaves it, then those
  components' fields by type, whatever their `_components.<i>` (`vector/gen2.rs`, `animal/brain/vector.rs`).
  FindLKP's sense memory (`entitiesWeAreAwareOf`, `recentAttackers`; § Record) is rebuilt from pre; a
  Target with GetEyeTransform on the path skips only in captures without it (before 2026-11-23).
  Vectors with it: data/vectors/server/npc-networking-sense (botfarm repro beside the bigmap bears).
  Items (`vector/items.rs`): an `Item` or `ItemContainer` is an id-less node recorded by value (`this`
  when first); its `info` is its ItemDefinition's itemid (unrecorded: the run is unmodelled on it). An
  arg names one as `{"item": uid}` / `{"container": uid}` (the node with that `uid`), an ItemDefinition
  as `{"itemid": n}`. Hand ports take them as `item::graph` refs (a `#[methods]` impl's `&mut self`
  is the graph, put back after); emitted bodies as `H::Item`/`H::Def`. A by-value `this`'s fields after
  the call are compared with its post (`Observed::this_node`).
  Needs out/truth/26139947 and the m2 map, else every vector skips. `<dir>/known.txt` (`<fn> <src> #
  why`, one per vector dir; the test fails on a line naming no vector of its dir) lists explained fails: reported KNOWN, test green, still fails for `porttags select
  --vectors` (docs/net/replay/REGRESS.md § Selective gate); the test says when one passes again. An input the capture
  lacks goes in `<dir>/unrecorded.txt` (its vector's fail is then `fail-unmodelled`), a capture that must run on its own
  map in `<dir>/own-map.txt` (`src/vector/captures.rs`). Excludes:
  `data/vector-probes/server/exclude.txt` (bare glob = never compared; `state: <glob>` = graph only;
  a `Class::*` glob matches statics only, never node fields). An entity field one fn never reads, its target not in
  the graph: `UNREAD_REFS` (`src/vector/statics.rs`), per fn and field, with the guard it is read past, if any.
- Engine-free crates without a hand harness: `crates/rsf-invoke` gives every `/// port:` fn of them a row,
  an invoker or the reason it has none (`rsf_vectors::reason`), generated from their sources by its build
  script (`tools/invokers`; `cargo run -p invokers -- . -v` lists every row). Params and struct fields are
  found by vanilla's name; one a fn can reach and the vector lacks is an `unmapped` skip, never a default.
  `RSF_VECTORS_DIR=<dir> cargo test -p rsf-invoke --test vectors -- --nocapture`. These calls have no
  world (`Observed::unobserved`): a vector that shows an effect they can't (`paired::unseen`) proves nothing.

### Frame count of det recordings

`clk[2]` is `Time.frameCount` as the method read it, unless the recording is a det one made from 2026-12-09 (8fa5f670e:
det mode rewrites the game's reads to `DetClock.FrameBase` + frames since start) by a tap without `DetClock.FrameCount()`
in `ProbeState.cs`: there it is Unity's raw count, and the vector belongs in `data/vectors/untrusted.tsv`.
To tell: a call that writes `IOEntity.lastUpdateBlockedFrame` writes the count it read, so it must equal that record's
`clk[2]` (all 98 such writes did, 2026-12-13); a stamp of 2^24 or more under a smaller `clk[2]` is the bad case.
Never correct `clk[2]` in an existing vector.

### Lost nulls

The old tap wrote null for a value it had no form for, whatever it held: plain objects, structs of several fields,
delegates, `EntityRef` (a path on to its `.uid` was right). A vector line without `enc` comes from it; the fixed tap
writes `{"$unrecorded": <type>}` there instead, and its nulls are real. `rsf_vectors::lost` drops both as a vector
loads, so they read as unrecorded everywhere, but a field `post` marks: vanilla wrote it, so ours must not hold null there.
Which old nulls: `data/vectors/lost-keys.tsv`, by the C# type the key ends on.
A vector whose fn, or a recorded direct callee, reads one by its IL (`lost-reads.tsv`) is refused, unless the node's disk
save carries it, only constructors assign it (the prefab's), or a longer key recorded its parts.
`tools/vector-lost.py <build> <dirs>` writes both tables; rerun it after adding vectors without `enc`, and per game build.
Kept as real, though some may be false: an entity's null (also written for a killed one or a prefab), a Transform's
(no collider), and a member declared as an interface or base class.

## Passive capture

Vectors for unvectored, wired fns from any vanilla session (`tools/passive-probes.sh`, `max`,
`RSF_VECTORS_DIR`): docs/net/PASSIVE-CAPTURE.md.

## World check (T4)

The same scenario on ours and on deterministic vanilla, end states diffed directly (no pins):
`rsf.dumpio` (last scenario line) logs `[rsf-tap] io <tag> <type> <currentEnergy> <flags>
<rustWattSeconds bits>` per live tagged IO entity. Vanilla: `OUT=out/io-world2 FRAMES=2600
RSF_DET_RANDLOG=1 RSF_DET_INVOKES=0-2600 RSF_SCENARIO=$(realpath data/scenarios/electricity.txt)
tools/locked.sh vanilla sh tools/determinism-run.sh`; ours + diff: `task io:world`
(`crates/rsf-server/tests/server/tests/io_world/`, the scenario at 1/32 s frames on vanilla's net ids, the census filling the
shared stream so invoke jitter is vanilla's; `RSF_IO_WORLD` = another server.log).

Every `task *:world` input is a box-local vanilla run under out/ (out/vectors/<set>, out/events11,
out/events13, out/io-world2), and a box move doesn't copy out/: re-capture each on the oracle install
from the capture line in its scenario's header (`data/scenarios/<x>.txt`) before running the check.

`navbuild_*` tests (unit/npc_navbuild.rs) read out/vectors/navbuild-e30: `O=$PWD/out/vectors/navbuild-e30; OUT=$O FRAMES=128
PROBES=<any probes toml> RSF_TAP_NAV=1 RSF_TAP_NAVGEO=$O/geo tools/locked.sh vanilla sh tools/determinism-run.sh` (55 s), then
`grep -a 'RustNavmesh.AddTile"\|RustNavmesh.FailTile"' $O/probe.jsonl > $O/navtiles.jsonl`.
