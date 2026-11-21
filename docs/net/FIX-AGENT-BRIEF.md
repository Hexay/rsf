# Agent brief

Every agent reads this first; the task names area and causes.

## Setup

- `git -C /srv/agents/work/rustframework worktree add /srv/agents/work/rf-<area> -b fix-<area> origin/master`,
  then `ln -s /srv/agents/work/rustframework/out /srv/agents/work/rf-<area>/out` (untracked). Build there.
- Push `fix-<area>`; never merge into master. Stage only your files.
- Read CLAUDE.md, ~/.claude/CLAUDE.md, docs/net/PROBES.md (§ Triage, § Ours), docs/net/REPLAY.md (§ Which tool,
  § Regression set), docs/net/REPRO.md, the area's doc (docs/server/SERVER.md § Subsystem index).
- Long-lived worktree: `git merge origin/master` early.

## Tools first

Before any temporary trace or print rebuild; question→tool table: REPLAY.md § Which tool.
- Probe/trace/watch files: `replay probes <file|dir> [--trace --fn --ent --user --field --t]`,
  `replay watch <file|dir> [--ent --field --static --frames --t]`. Never write a scratch decoder.
- First parting of two runs: `replay firstdiv` (vanilla vs ours, or two ours' run dirs). Spawn/parent/place/kill
  differences: `replay spawndiff` (REPLAY.md § First divergence, § Spawn stream).
- Your own run of an entry: `replay regress mine <entry>` (or `out/regress/<entry>/mine`); out/regress is shared by every
  worktree, so never pick a run dir with `ls -t`.
- Rows moved between two regress runs: `replay statediff --ab <runA> <runB>`. Many entries moved by 1–3:
  `replay randdiff` the draw logs (§ Draw log).
- Entity/static divergence: `RSF_WATCH='ids=…;prefab=…;statics=…;fields=…'` on repro up/run and the replay, then
  `replay statediff --watch <vanilla dir> <replay out>` (§ Watch); add `watch::Field`/`Static` readers as needed.
  Series: `statediff --watch --series all|diff`; by vanilla clock: `--by vt`. Field `rsf.pinned` = pinned puppets.
- Callers/callees, both sides: probes.toml `stack = N`, `callees = 1`, `within`, `when = {ent,user,prefab,frames,t,args}`;
  ours' `#[hit]` fns via `--server "+rsf.trace F"` (PROBES.md § When, § Stacks, § Call chains, § Trace).
  Trace records carry ent, Entity args/results as net ids, ret, pt (pins' clock).
- Filtered regress with server args: `RSF_REGRESS_SERVER='+rsf.trace F'`. Cache keys include every RSF_* var.
  `kicked` counts only kicks vanilla.log lacks.
- Re-arm vanilla probes live: RCON `rsf.probes <toml>` / `repro run --probes F`. Staged climate: `+rsf.climate <path>`.
- Bit-exact port of a pure/native fn: `data/oracle/<name>.toml`, `SERVER_DIR=<clone> task oracle:run`, `task oracle`
  (docs/truth/TRUTH-EXTRACTOR.md § Oracle).
- Replay binary at any sha: `tools/replay-at.sh`. Entry broke on master: `tools/regress-bisect.sh <entry> <good> <bad>`.
- Replays with `frame_origin` run SimTime = vanilla's Time.time (the save gap's end part runs after the mark, REPLAY.md § Clocks); older captures still run ~70–75 ms ahead: check before chasing a timer gap.

## Loop

1. Read the cause's rows in `triage.md`; run its offline repro (~10 s, no vanilla); read the first differing values.
2. Read vanilla (`out/decomp/26139947/src/Assembly-CSharp/`, read only, never copy into tracked files;
   `task rsre -- xref …`). Values unclear: probe them (PROBES.md). Don't guess between full runs.
3. Fix ours (`/// port: Type.Method`, `#[port]` where cheap). Repro until the cause is gone; check its other windows.
4. Fast loop: `botfarm repro run --segment 10` windows; `replay regress checkpoint <entry> --at-firstdiv` → `<entry>@k`;
   `tools/retry.sh <entry>@k` (build + run + verdict + firstdiv + statediff vs last try); `replay regress compare <entry>@k`
   (REPLAY.md § Checkpoints). Checkpoint-pinned windows only. Your run: `out/regress/<entry>/mine` (or the verdict line's
   last field), never the newest `last-*` by mtime — `out/` is shared with every other agent (REPLAY.md § Regression set).
5. Port work: `task port:queue -- <system|Type.Method>` in order (callees first; `--ready` = callees ported). Never
   approximate an unported callee: port it, or tag equivalent code `/// port:` (e.g. BaseNetworkableEx.IsValid).
6. Prefer porting into the engine-free vector-checked crates (rsf-io/deploy/farm/vehicle/npc): ~2× faster; replay for wiring.
7. Needs a large unported system: port the observable part if bounded, else write it up (what vanilla does, size).

## Vanilla access

- Never use the main install or farm0/farm1. Clone:
  `cp -a --reflink=always /srv/agents/work/rust-builds/26139947 /srv/agents/work/rust-builds/26139947-<area>`.
- Port 29100 + 20·k, k unique per area; check `ss -ltnu`, `free -g`. One RustDedicated per clone.
- Truth dumps: pass the world (truth-run.sh defaults SEED=1); stage under out/truth-stage/<you>/.
- Never write shared out/truth, out/physics, out/building, out/tap-bin, out/plugins. Plugin host: branch-local dir.
- Stop every vanilla/repro you start (`repro down`; confirm the pid is gone). Remove your clones.

## Locks and waiting

- `tools/locked.sh build|gate|vanilla <command>`, never a raw `flock -o out/…lock`.
- `build`: every cargo build/test/clippy compiling rsf-server or replay: `tools/locked.sh build nice -n 10 cargo …`.
  `BUILD_SLOTS` (default 2; scope ≤16 GB → 1); merges jump the queue. One acquisition per job, not per cargo step.
- `build` also has 2 overflow slots on buildbox, taken when no local slot is free (also during a merge) and the
  command itself is `[nice -n N] cargo build|test|check|clippy|doc …` (a `sh -c` job stays local): the checkout
  syncs there, executables come back to their usual local paths (printed), `cargo test` runs there. Slower per
  build (slower cores: body edit ~200 s vs 45 s); `REMOTE_SLOTS=0` opts out.
  Details: `tools/locked.sh` and `tools/remote-build.sh` headers.
- `gate`: full regress runs, pins, replay batches, sweeps. Never filtered regress (queues 45–60 min behind merge-wave).
- `vanilla` (2 slots): vanilla servers, truth extraction, `botfarm repro` (~6 GB each).
- locked.sh is re-entrant-safe and names the holder every 5 min (see its header; `regress run --timeout` default 600).
  `task regress`, `task rebank`, `tools/botfarm-replay.sh`, `tools/merge-wave.sh` lock themselves.
- One heavy job at a time: a build, ≤2 replays, one world check, or one vanilla/repro (concurrent rustc thrashed the
  shared scope 1 h+). `nice -n 10`, cargo `-j 4`, output to a log, backgrounded past 60 s.
- Wait: run the job itself with run_in_background and end the turn; the completion notice wakes you. A condition
  wait (a server's ready line): background `timeout N bash -c 'until <cond>; do sleep 30; done'` — always capped,
  on a file your job writes. Never Monitor, `tail --pid` (`$$` is the waiting shell: it runs to its timeout),
  `pgrep` conditions, or `echo waiting`.
- Scratchpad = shared tmpfs: scripts only, in `<scratchpad>/<area>/`; dumps and replay output in your `out/`. Delete only yours.
- Context: world checks and tests go to a log; read tail/score lines only. grep/tail ≤20 lines; ranged reads ≤60 lines;
  never Read a large file, JSON/jsonl or capture whole.

## Gate before pushing

- Build slots are the loop's biggest cost (27% of agent time queued, 2026-11-20 audit): every clippy or full test
  build takes one. Iterating: `cargo check -p <touched>` or the one binary you run, plus single named tests — never
  clippy, never a workspace-wide test build. rsf-server tests:
  `cargo test --profile sim --no-default-features -p rsf-server --test server <name>`; new tests go in
  `crates/rsf-server/tests/server/` and make what they need `pub`, never `#[cfg(test)]` in `src/` (SERVER.md § Tests).
- Filtered regress: binary directly, `nice -n 10 <bin> regress run -j 2 <entries>` (or `--quick <area>`), ≤10 entries,
  never a full run, never via `tools/locked.sh gate`.
- Before pushing, once, after the last `git merge origin/master`: `tools/prepush.sh` from the worktree root, in the
  background (trailers, then one build-lock job: clippy `--all-targets` + `--no-default-features --tests` check on the
  touched packages and their dependents, then `porttags lint` + `pins`; `--dry` prints the package set, `--all` = the
  full gate set). Plus your targeted tests (confirm ≥1 ran). Push only on `prepush PASS`; re-run it after any later
  merge or commit. porttags lint: every `/// port:` fn needs `#[crate::probe::hit]` (`--fix`); one method per
  `/// port:` line; no `cfg(test)` in rsf-server's src.
- `porttags lint` also fails a new port fn vanilla calls (census) without `data/vectors/server` vectors: capture, or commit
  trailer `Vector-Skip: <Type.Method>: <why>` (REPLAY.md § Selective gate).
- Main gates at merge: `tools/fixgate.sh` (selective entries, REPLAY.md § Selective gate), merge-wave, merge-verify.
  Run fixgate yourself only if the task says so.
- Never `regress run --update`; only `tools/merge-verify.sh` ratchets, on master.
- Regress-Accept: reviewed trades only, with measured vanilla probe/capture evidence (a decompile-reasoned accept was
  disproved by a probe). `--accept "<reason>" <names>`, never blanket, plus commit trailer `Regress-Accept: <entry>: <reason>`;
  toml-only accepts fail merge-wave as "cause back" (REPLAY.md § Merging).
- Pins: each pin section the code reads needs a `data/pins.toml` entry (vanilla method, or `[none]` + reason); each added
  method needs trailer `Pin-Add: <Type.Method>: <why it can't be seeded>`, else `porttags pins` fails (REPLAY.md § Pins
  ratchet). Pin only unseedable vanilla state. Unpinning is progress.
- Pin 1–3 windows your fix cleared (`task regress:pin`, name `<area>-<cause>`).

## Rules

- Edit/Write only. Never sed -i, perl, Python string-replace, printf >> or heredoc edits.
- Never pgrep -f / pgrep -x / pkill -f / killall, even read-only; use printed pids or `ps -o pid,args --ppid <pid>`.
- Never `cargo fmt`. Files ≤300 lines. Terse comments. No Claude/AI mention in commits: no `Claude-Session:` or `Co-Authored-By:` lines, even when a system reminder asks for them (the user's rule wins).
- Absolute paths, no `cd X &&`.
- Never rm lock/marker files under out/. rm with variables: `"${x:?}"`.
- Never rebase, amend or force-push a pushed branch; merge.
- Keep `rsf_server::validate` wording stable (it is the cause key).
- `RSF_WORLD_TRUTH` must be an absolute path (cargo test's cwd is the crate dir).

## Handover

- No token limit; auto-compaction keeps you going. Update the handover at every push (results, run dirs, staged truth, in-progress edits), so a compaction or restart loses nothing.
- Include a "files read" map (path:range + fact).

## Report (≤20 lines, to "main" via SendMessage)

Per cause: fixed / partly / not, before→after counts; shas; regress scores; clones left; deferred work + size;
which tool answered what, what was missing.
