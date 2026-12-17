# Oracle batch: per-fn proof by differential

Every seeded fn runs the same inputs through vanilla (its own managed method under the install's Mono:
`tools/mono-oracle`) and through ours: side `hand` is rsf-server's vector bench plus the engine-free
crates' vector tests (batch.py `ENGINE_FREE`; per vector a fail outranks a pass outranks a skip), side
`emit` is rsf-server's bench running the emitted bodies. The result is one pass/fail/skip row per fn and side.

```sh
python3 -I tools/oracle/batch.py                    # background it: builds, vanilla, both ours sides
python3 -I tools/oracle/batch.py --only BaseOven    # a type or fn prefix; doesn't advance the incremental state
python3 -I tools/oracle/batch.py --install          # also copy proven.tsv to data/oracle/proven.tsv (ship it)
  [--mut 16] [--max-seeds 24] [--sides hand,emit] [--all] [--skip-vanilla] [--seeds DIR …]
```

Code: `tools/oracle/{batch,table}.py`, `tools/mono-oracle/src/{synth,ranges}.rs`, `rsf_vectors::paired`,
`RSF_VECTORS_OUTCOMES`/`RSF_VECTORS_EMIT` in `crates/rsf-server/tests/vectors.rs`, `porttags changed`.
Tests: `python3 -I -m unittest discover -s tools/oracle`, `cargo test -p rsf-vectors --lib paired`.

## Inputs

Seeds are recorded pre-states: `data/vectors`, `out/autoprobe/vec-er`, `vec-near` and `vec-all` when
captured (`--seeds` replaces the list), at most `--max-seeds` per fn, none from `data/vectors/untrusted.tsv`. A seed counts only when the oracle
replays it faithfully: its self-check (vanilla re-run on `pre` against the recorded `post`/`ret`) passes.
Else the fn's row says why (`vanilla: self-check: <field>` or `vanilla: seed: <skip>`), which is oracle
or capture work, not a port bug.

Each trusted seed yields itself plus `--mut` mutations. A mutation redraws ~30% of node fields and half
the args from the ranges every seed observed for that `Type.path` / `arg:Fn.name` (ranges.rs): an
observed value, or an int / f32 between the observed min and max; an array (Vector3, Quaternion, list)
only as a whole observed value. Kept as recorded: wiring (vfuzz.rs `wiring`), poses and collection
members (ranges.rs `pinned`), values holding a node's net id (references), nulls, doubles, paths the
oracle can't build. A saved node without a recorded position or rotation gets its save's `baseEntity.pos` /
`rot` (pose.rs).

Widen pass (widen.rs): a fn whose every in-range input was a no-op (a guard or getter false on every recorded
state) gets single-field edits past the observed ranges: a bool flipped, each bit of a `*flags` int, edge ints
and floats; up to 512 per fn, src suffix `~wN`. Only the ones vanilla acts on are kept, so a `~w` fail may be
a state play never reaches: check it before porting to it.
Vanilla runs each input; what it changed (fields read back before vs after, statics, Random state, a
recorded `ret`) becomes a synthetic vector in `out/oracle/inputs/vectors/<fn>.jsonl` (`partial`:
callees aren't observed). An input vanilla threw on, a duplicate, or a no-op (nothing changed, default
or no return) is counted in `inputs/vanilla/<fn>.json` and not written, except the first 16 no-ops per fn that
returned a default (`false`, 0; `defaults`): a port that always returns `true` fails those.

### Items

Item args and by-value nodes follow docs/net/PROBES.md § Vectors, items. The oracle builds each itemid a
vector names (an Item's `info`, an `{"itemid": n}` arg) as an ItemDefinition from out/truth/26139947/items.json,
its scalar fields, enums and `itemMods` (components by `$type`), before any field is set (itemdefs.rs); object
refs stay null and ModInit doesn't run. A seed whose Item lacks `info` runs once per candidate definition
(condition max and stack size fit, up to 24, src `@i<itemid>`), keeping the first 2 whose self-check passes.
`mono-oracle itemgen FNS.txt DIR` seeds Item / ItemContainer fns nothing captured (itemgen.rs): every
overload it can fill, over 7 unlike definitions, only the fields ours' item graph reads. Those seeds have no
post, so synth trusts them without a self-check (src `itemgen#`).

## Proof

Per input: PASS only when both sides ran (vanilla didn't throw, ours didn't skip), ours matched every
value vanilla changed, and at least one value was paired (`paired::count`: a changed field ours
reported, a non-default `ret`, a changed static or Random state, a kill, a save the fn wrote). Zero paired is
SKIP, never PASS. Recorded vectors pair nothing in two cases (`rsf_vectors::evidence`): the fn returns a value and the
vector has no `ret` (`data/vectors/returns.tsv`, from `tools/vector-returns.py`; rerun it after adding vectors), or
only a save changed and no leaf `data/vectors/save-writes.tsv` lists for the fn did. Add a row there only with the
write site read off the decompiled fn; an unlisted fn stays unverified and `porttags progress` names it. Two rules read
what the IL can return (`evidence::returns`, `data/vectors/outcomes.tsv` from `tools/vector-outcomes.py`, per game build):
a bool or enum fn needs two different returns among its passes unless its IL has only one value; a fn whose whole body is a
constant return is proven by one pass with that return recorded: false, 0, null or empty only if a kept value of `this`
was compared, any other value unless ours wrote to `this`. Per fn and side: FAIL when any input fails (fail-unmodelled included: ours lacks a `pre`
field), PASS when at least one input passes paired, else SKIP with the top reason.

## Outputs (out/oracle/, never tracked)

- `table.tsv`: fn, side (hand|emit), status, input counts, paired values, seeds/trusted, census calls,
  first differing field and input, reason, sha ours ran at.
- `fails.md`: FAIL rows ranked by census calls, each with its `task stepdiff` line; then skip reasons by
  fn count. Hand fails go to whoever owns the port, emit fails to the translator, fail-unmodelled and
  unbound-member skips to binds.
- `proven.tsv`: § Proven.
- `inputs/` (synthetic vectors hold Facepunch-derived values: local only), `results/<side>/<fn>.json`,
  `runs/`, `logs/`, `state.json`.

## Proven

A fn is oracle-proven when its hand side is PASS, or its emitted body is PASS and no hand port runs it.
`--install` copies `proven.tsv` to `data/oracle/proven.tsv`; `porttags progress` counts every listed
fn that a port tag covers as verified (verified.rs `ORACLE_PROVEN`) and prints the proven count.

## Trend

`out/proof/history.tsv`: one row per master tip (commit date, commit, verified, passing-vector fns, fns with a
recorded input, oracle-proven called fns), appended by `tools/vecstatus-after.sh` after each landing's status files;
`out/proof/verified/<sha>.txt` beside it lists that tip's verified fns (`comm -23 old new` = what dropped). By hand:
`cargo run -q --profile sim -p porttags -- progress --systems --rev <sha> --history out/proof/history.tsv`.
Refreshing the oracle part, incremental (only fns whose inputs or `porttags changed` tags moved since the last run):
from a slot at origin/master, `python3 -I tools/oracle/batch.py --install` (background), commit
`data/oracle/proven.tsv`, `tools/ship.sh`; the landing appends the row.

## Incremental

Vanilla: a fn reruns when its key changes (its seeds, the ranges they draw from, `--mut`, and the
sources in batch.py `ORACLE_SRCS`). A fn whose run crashed Mono is recorded `crashed` and skipped; the
driver restarts synth (up to 50 times). A fn over 300 s, or that takes synth past 4 GB (ordinary peak 1.8 GB),
is killed and recorded `hung` the same way (limits.py; synth runs in a 6 GB scope as backstop and dies with limits.py). One synth runs on the
box at a time, batch or not (docs/net/LOCKS.md § Memory admission). Ours: a fn reruns when its inputs' key changed, it has no
result, or `porttags changed --base <last run's sha>` names its tag; `ALL`, a dirty tree at the last run
or `--all` reruns every fn, and any change under the emit sources reruns the emit side.

## Limits

- Callees are not compared (the oracle echoes the seed's calls); nor are invokes.
- A fn's stale outputs stay when its seeds disappear.
- Engine calls the oracle routes are listed in mono-oracle icalls.rs / engine.rs; any other throws
  MissingMethodException (a SKIP). Physics queries and Rigidbody writes are left unrouted on purpose: a stub
  would let vanilla act on a world the oracle doesn't have.
- Items (§ Items) carry no definition object refs, no parent/contents links, and no ItemMod `this`. A
  definition's non-ItemMod components (ItemModDeployable, ItemModConsumable) aren't built: the engine stub
  has one component per GameObject, so `info.GetComponent<T>()` is null.
